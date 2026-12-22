//! Native Service Control Manager entry point for the Windows MSI.
use anyhow::{Context, Result};
use std::{env, ffi::OsString, fs, time::Duration};
use tokio::sync::watch;
use windows_service::{
    define_windows_service,
    service::{
        ServiceControl, ServiceControlAccept, ServiceExitCode, ServiceState, ServiceStatus,
        ServiceType,
    },
    service_control_handler::{self, ServiceControlHandlerResult},
    service_dispatcher,
};

const NAME: &str = "TTSWorkbench";
define_windows_service!(service_main, start);

/// The OS closes this non-inheritable handle even on forced termination.
/// Keep it alive for the entire process, including the SCM status callback.
pub fn contain_children() -> Result<()> {
    let mut limits = win32job::ExtendedLimitInfo::new();
    limits.limit_kill_on_job_close();
    let job = win32job::Job::create_with_limit_info(&limits)?;
    job.assign_current_process()?;
    let _process_lifetime = job.into_handle();
    Ok(())
}

pub fn dispatch() -> Result<()> {
    service_dispatcher::start(NAME, service_main)?;
    Ok(())
}

fn start(_: Vec<OsString>) {
    if let Err(error) = run_service() {
        if let Some(home) = crate::env_path("ProgramData") {
            let _ = fs::write(
                home.join("TTSWorkbench/service-error.log"),
                format!("{error:#}"),
            );
        }
    }
}

fn run_service() -> Result<()> {
    let (stop, mut stopped) = watch::channel(false);
    let handle = service_control_handler::register(NAME, move |control| {
        match control {
            ServiceControl::Stop | ServiceControl::Shutdown => {
                let _ = stop.send(true);
            }
            ServiceControl::Interrogate => {}
            _ => return ServiceControlHandlerResult::NotImplemented,
        }
        ServiceControlHandlerResult::NoError
    })?;
    let report = |state, code| {
        let pending = matches!(
            state,
            ServiceState::StartPending | ServiceState::StopPending
        );
        handle.set_service_status(ServiceStatus {
            service_type: ServiceType::OWN_PROCESS,
            current_state: state,
            controls_accepted: if state == ServiceState::Running {
                ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN
            } else {
                ServiceControlAccept::empty()
            },
            exit_code: ServiceExitCode::Win32(code),
            checkpoint: u32::from(pending),
            wait_hint: if pending {
                Duration::from_secs(30)
            } else {
                Duration::ZERO
            },
            process_id: None,
        })
    };
    report(ServiceState::StartPending, 0)?;
    let result = (|| {
        let home = crate::env_path("ProgramData")
            .context("ProgramData unavailable")?
            .join("TTSWorkbench");
        env::set_current_dir(&home)?;
        env::set_var("TTS_WB_HOME", &home);
        crate::run(
            || {
                report(ServiceState::Running, 0)?;
                Ok(())
            },
            async move {
                let _ = stopped.changed().await;
                let _ = report(ServiceState::StopPending, 0);
            },
        )
    })();
    report(ServiceState::Stopped, u32::from(result.is_err()))?;
    result
}
