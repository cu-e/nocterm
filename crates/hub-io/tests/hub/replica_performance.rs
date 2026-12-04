use super::{account::Device, account::unique, hub};
use futures::executor::block_on;
use nocterm_connections_model::{
    profiles::Profile,
    replica::{ProfileReplica, RemoteBody, ReplicaCursor},
    test_support::profile_id_for,
};
use nocterm_session::{Auth, Target};
use std::{io::Write as _, time::Instant};

fn profile(name: String) -> Profile {
    Profile {
        id: profile_id_for(&name),
        name,
        description: String::new(),
        notes: String::new(),
        options: Default::default(),
        target: Target::new("ci", "initial.example", 22),
        auth: Auth::Password,
        credential: None,
        launch: None,
        icon: None,
        icon_color: None,
        country: None,
        group: None,
        jump_hosts: Vec::new(),
    }
}

fn read_all(
    replica: &dyn ProfileReplica,
    mut cursor: Option<ReplicaCursor>,
) -> (ReplicaCursor, Vec<RemoteBody>, usize) {
    let mut bodies = Vec::new();
    for pages in 1..=256 {
        let page = block_on(replica.changes(cursor.clone())).unwrap();
        bodies.extend(page.changes.into_iter().map(|change| change.body));
        if !page.more {
            return (page.cursor, bodies, pages);
        }
        assert_ne!(cursor.as_ref(), Some(&page.cursor));
        cursor = Some(page.cursor);
    }
    panic!("profile feed exceeded the application page limit");
}

#[test]
#[ignore = "manual benchmark on a dedicated live Hub account"]
fn measure_live_profile_feed() {
    let hub = hub().expect("configure a dedicated live Hub account");
    let (first, _) = Device::sign_in(&hub);
    let (second, _) = Device::sign_in(&hub);
    let sender = first.account(&hub).replica().unwrap();
    let receiver = second.account(&hub).replica().unwrap();
    let (start_cursor, _, _) = read_all(receiver.as_ref(), None);
    let prefix = unique("perf-profile");
    let mut sent: Vec<_> = (0..512)
        .map(|index| {
            let profile = profile(format!("{prefix}-{index:04}"));
            let version = block_on(sender.put(profile.clone(), None)).unwrap();
            (profile, version)
        })
        .collect();

    let start = Instant::now();
    let (mut cursor, received, pages) = read_all(receiver.as_ref(), Some(start_cursor));
    let catch_up = start.elapsed();
    assert!(
        received.into_iter().eq(sent
            .iter()
            .map(|(profile, _)| RemoteBody::Present(Box::new(profile.clone()))))
    );

    let (profile, version) = sent.last_mut().unwrap();
    let mut empty = Vec::with_capacity(9);
    let mut edit = Vec::with_capacity(9);
    for trial in 0..9 {
        let start = Instant::now();
        let page = block_on(receiver.changes(Some(cursor.clone()))).unwrap();
        empty.push(start.elapsed());
        assert!(page.changes.is_empty() && !page.more);
        assert_eq!(page.cursor, cursor);

        profile.target.host = format!("updated-{trial}.example");
        *version = block_on(sender.put(profile.clone(), Some(*version))).unwrap();
        let start = Instant::now();
        let page = block_on(receiver.changes(Some(cursor))).unwrap();
        edit.push(start.elapsed());
        assert!(!page.more);
        let [change] = page.changes.as_slice() else {
            panic!("expected exactly one remote edit");
        };
        assert_eq!(change.body, RemoteBody::Present(Box::new(profile.clone())));
        assert_eq!(change.version, *version);
        cursor = page.cursor;
    }
    for (profile, version) in sent {
        block_on(sender.delete(profile.id, version)).unwrap();
    }
    empty.sort_unstable();
    edit.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "512 profiles, {pages} pages, catch-up {catch_up:?}, unchanged {:?}, one incoming edit {:?}",
        empty[4], edit[4]
    )
    .unwrap();
}
