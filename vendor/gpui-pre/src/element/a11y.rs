//! Element prepaint contributions to the frame's accessibility tree.

// Nocterm: carry the accepted parent ID through prepaint instead of rehashing its path.

use super::{Element, GlobalElementId};
use crate::{A11ySubtreeBuilder, Bounds, Pixels, Window};
use accesskit::{Node, NodeId, Rect};

pub(super) fn push_element(
    element: &impl Element,
    global_id: &GlobalElementId,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) -> Option<NodeId> {
    let role = element.a11y_role()?;
    let node_id = global_id.accesskit_node_id();
    let mut node = Node::new(role);
    let scale = window.scale_factor();
    node.set_bounds(Rect {
        x0: (bounds.origin.x.0 * scale) as f64,
        y0: (bounds.origin.y.0 * scale) as f64,
        x1: ((bounds.origin.x.0 + bounds.size.width.0) * scale) as f64,
        y1: ((bounds.origin.y.0 + bounds.size.height.0) * scale) as f64,
    });
    element.write_a11y_info(&mut node);
    window.a11y.node_bounds.insert(node_id, bounds);
    if !window.a11y.nodes.push(node_id, node) {
        return None;
    }

    #[cfg(debug_assertions)]
    {
        let creator = creator(element, global_id, window);
        window.a11y.nodes.record_node_info(
            node_id,
            crate::window::a11y::debug::NodeDebugInfo {
                synthetic: false,
                view: creator.view,
                element_id: creator.element_id,
                source_location: creator.source_location,
            },
        );
    }
    Some(node_id)
}

pub(super) fn finish_element<E: Element>(
    element: &mut E,
    prepaint: &mut E::PrepaintState,
    _global_id: &GlobalElementId,
    node_id: NodeId,
    window: &mut Window,
) {
    #[cfg(debug_assertions)]
    let creator = creator(element, _global_id, window);
    let mut builder = A11ySubtreeBuilder::new(node_id, &mut window.a11y.nodes);
    #[cfg(debug_assertions)]
    {
        builder = builder.with_creator(creator);
    }
    element.a11y_synthetic_children(prepaint, &mut builder);
    window.a11y.nodes.pop();
}

#[cfg(debug_assertions)]
fn creator(
    element: &impl Element,
    global_id: &GlobalElementId,
    window: &Window,
) -> crate::window::a11y::debug::NodeCreator {
    crate::window::a11y::debug::NodeCreator {
        view: window
            .a11y
            .view_type_names
            .get(&window.current_view())
            .copied(),
        element_id: global_id.0.last().map(|id| format!("{id:?}")),
        source_location: element.source_location(),
    }
}
