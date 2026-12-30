//! Attach a suspended child to a job before it can spawn descendants. The
//! inner guard also kills/reaps the child if job setup fails after spawn.
use process_wrap::std::{ChildWrapper, CommandWrap, CommandWrapper, JobObject};
use std::{io, os::windows::process::CommandExt as _, process::Command};

const CREATE_SUSPENDED: u32 = 0x0000_0004;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

pub(super) fn spawn(command: Command) -> io::Result<Box<dyn ChildWrapper>> {
    CommandWrap::from(command)
        .wrap(Guard)
        .wrap(JobObject)
        .spawn_with(|command| {
            // process-wrap 9.1.1 cannot see its CreationFlags wrapper during
            // JobObject setup. Set both flags after its pre-spawn hook.
            command
                .creation_flags(CREATE_SUSPENDED | CREATE_NO_WINDOW)
                .spawn()
        })
}

#[derive(Debug)]
struct Guard;

impl CommandWrapper for Guard {
    fn wrap_child(
        &mut self,
        child: Box<dyn ChildWrapper>,
        _: &CommandWrap,
    ) -> io::Result<Box<dyn ChildWrapper>> {
        Ok(Box::new(OwnedChild(Some(child))))
    }
}

#[derive(Debug)]
struct OwnedChild(Option<Box<dyn ChildWrapper>>);

impl ChildWrapper for OwnedChild {
    fn inner(&self) -> &dyn ChildWrapper {
        self.0.as_deref().unwrap()
    }
    fn inner_mut(&mut self) -> &mut dyn ChildWrapper {
        self.0.as_deref_mut().unwrap()
    }
    fn into_inner(mut self: Box<Self>) -> Box<dyn ChildWrapper> {
        self.0.take().unwrap()
    }
}

impl Drop for OwnedChild {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.start_kill();
            let _ = child.wait();
        }
    }
}
