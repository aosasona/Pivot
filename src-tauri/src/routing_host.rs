//! Out-of-process owner for latency-sensitive DirectInput and vJoy routing.
//!
//! The host is another invocation of `Pivot.exe` in a headless mode. It uses
//! authenticated loopback IPC and deliberately survives loss of the desktop
//! process so a WebView or shell crash cannot immediately remove wheel input.

use crate::{RoutingHostConfiguration, VirtualRoutingState, VirtualRoutingStatus};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{Ipv4Addr, SocketAddr, SocketAddrV4, TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::Command,
    sync::Mutex,
    time::{Duration, Instant},
};

const HOST_ARGUMENT: &str = "--routing-host";
const CONNECT_TIMEOUT: Duration = Duration::from_millis(500);
const START_TIMEOUT: Duration = Duration::from_secs(5);
const MAX_MESSAGE_BYTES: u64 = 4 * 1024 * 1024;

pub const fn enabled() -> bool {
    true
}

#[derive(Clone, Serialize, Deserialize)]
struct HostDescriptor {
    process_id: u32,
    port: u16,
    token: String,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
enum HostRequest {
    Status {
        token: String,
    },
    Start {
        token: String,
        configuration: Box<RoutingHostConfiguration>,
    },
    Configure {
        token: String,
        desktop_process_id: u32,
        crash_restart_attempts: u8,
        start_minimized: bool,
    },
    Stop {
        token: String,
    },
    Shutdown {
        token: String,
    },
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
enum HostResponse {
    Status { status: Box<VirtualRoutingStatus> },
    Error { message: String },
    ShuttingDown,
}

struct SupervisorRuntime {
    descriptor: Option<HostDescriptor>,
    desired: Option<RoutingHostConfiguration>,
    last_recovery_attempt: Option<Instant>,
    consecutive_failures: u32,
    crash_restart_attempts: u8,
    start_minimized: bool,
}

pub struct RoutingHostSupervisor {
    data_dir: PathBuf,
    runtime: Mutex<SupervisorRuntime>,
}

impl RoutingHostSupervisor {
    pub fn new(data_dir: PathBuf, crash_restart_attempts: u8, start_minimized: bool) -> Self {
        Self {
            data_dir,
            runtime: Mutex::new(SupervisorRuntime {
                descriptor: None,
                desired: None,
                last_recovery_attempt: None,
                consecutive_failures: 0,
                crash_restart_attempts,
                start_minimized,
            }),
        }
    }

    pub fn configure(
        &self,
        crash_restart_attempts: u8,
        start_minimized: bool,
    ) -> Result<(), String> {
        let descriptor = self.ensure_host()?;
        let response = send_request(
            &descriptor,
            HostRequest::Configure {
                token: descriptor.token.clone(),
                desktop_process_id: std::process::id(),
                crash_restart_attempts,
                start_minimized,
            },
        )?;
        response_status(response)?;
        let mut runtime = self.runtime.lock().map_err(|error| error.to_string())?;
        runtime.crash_restart_attempts = crash_restart_attempts;
        runtime.start_minimized = start_minimized;
        Ok(())
    }

    pub fn start(
        &self,
        configuration: RoutingHostConfiguration,
    ) -> Result<VirtualRoutingStatus, String> {
        let descriptor = self.ensure_host()?;
        let response = send_request(
            &descriptor,
            HostRequest::Start {
                token: descriptor.token.clone(),
                configuration: Box::new(configuration.clone()),
            },
        )?;
        let status = response_status(response)?;
        let mut runtime = self.runtime.lock().map_err(|error| error.to_string())?;
        runtime.desired = Some(configuration);
        runtime.consecutive_failures = 0;
        runtime.last_recovery_attempt = None;
        Ok(status)
    }

    pub fn adopt(&self, configuration: RoutingHostConfiguration) -> Result<(), String> {
        let mut runtime = self.runtime.lock().map_err(|error| error.to_string())?;
        runtime.desired = Some(configuration);
        Ok(())
    }

    pub fn existing_status(&self) -> Result<Option<VirtualRoutingStatus>, String> {
        let Some(descriptor) = read_descriptor(&self.data_dir)? else {
            return Ok(None);
        };
        let status = response_status(send_request(
            &descriptor,
            HostRequest::Status {
                token: descriptor.token.clone(),
            },
        )?)?;
        self.runtime
            .lock()
            .map_err(|error| error.to_string())?
            .descriptor = Some(descriptor);
        Ok(Some(status))
    }

    pub fn stop(&self) -> Result<VirtualRoutingStatus, String> {
        let descriptor = self.current_descriptor()?;
        let mut runtime = self.runtime.lock().map_err(|error| error.to_string())?;
        runtime.desired = None;
        runtime.consecutive_failures = 0;
        runtime.last_recovery_attempt = None;
        drop(runtime);
        let Some(descriptor) = descriptor else {
            return Ok(VirtualRoutingStatus::default());
        };
        response_status(send_request(
            &descriptor,
            HostRequest::Stop {
                token: descriptor.token.clone(),
            },
        )?)
    }

    pub fn shutdown(&self) {
        let _ = self.shutdown_and_wait(Duration::from_secs(2));
    }

    pub fn shutdown_and_wait(&self, timeout: Duration) -> Result<(), String> {
        let Some(descriptor) = self.current_descriptor()? else {
            return Ok(());
        };
        let response = send_request(
            &descriptor,
            HostRequest::Shutdown {
                token: descriptor.token.clone(),
            },
        );
        if let Ok(mut runtime) = self.runtime.lock() {
            runtime.desired = None;
            runtime.descriptor = None;
        }
        match response {
            Ok(HostResponse::ShuttingDown) => {}
            Ok(HostResponse::Error { message }) => return Err(message),
            Ok(HostResponse::Status { .. }) => {
                return Err("Pivot's routing host did not accept the shutdown request.".to_owned());
            }
            Err(error) if process_is_running(descriptor.process_id) => return Err(error),
            Err(_) => return Ok(()),
        }

        let started = Instant::now();
        while process_is_running(descriptor.process_id) {
            if started.elapsed() >= timeout {
                return Err(format!(
                    "Pivot's routing host did not exit within {} seconds.",
                    timeout.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        Ok(())
    }

    /// Checks the host and restores the last requested configuration after an
    /// unexpected host or worker failure. Returns `Some` only when status was
    /// refreshed or a recovery attempt produced a user-visible result.
    pub fn watchdog_tick(&self) -> Result<Option<VirtualRoutingStatus>, String> {
        let desired = self
            .runtime
            .lock()
            .map_err(|error| error.to_string())?
            .desired
            .clone();
        let Some(desired) = desired else {
            return Ok(None);
        };
        let current = self.current_descriptor()?.and_then(|descriptor| {
            send_request(
                &descriptor,
                HostRequest::Status {
                    token: descriptor.token.clone(),
                },
            )
            .ok()
            .and_then(|response| response_status(response).ok())
        });
        if current.as_ref().is_some_and(|status| status.active) {
            let mut runtime = self.runtime.lock().map_err(|error| error.to_string())?;
            runtime.consecutive_failures = 0;
            runtime.last_recovery_attempt = None;
            return Ok(current);
        }

        let retry_after = {
            let runtime = self.runtime.lock().map_err(|error| error.to_string())?;
            Duration::from_secs(match runtime.consecutive_failures {
                0 => 0,
                1 => 1,
                2 => 2,
                _ => 5,
            })
        };
        {
            let runtime = self.runtime.lock().map_err(|error| error.to_string())?;
            if runtime
                .last_recovery_attempt
                .is_some_and(|attempt| attempt.elapsed() < retry_after)
            {
                return Ok(current);
            }
        }

        // An inactive host may still contain a finished worker handle. Ask it
        // to clear that stale session before starting the desired route again.
        // If the host process itself is gone this request simply fails and
        // `start` replaces it below.
        if let Ok(Some(descriptor)) = self.current_descriptor() {
            let _ = send_request(
                &descriptor,
                HostRequest::Stop {
                    token: descriptor.token.clone(),
                },
            );
        }
        let result = self.start(desired);
        if let Err(error) = &result
            && let Ok(mut runtime) = self.runtime.lock()
        {
            runtime.consecutive_failures = runtime.consecutive_failures.saturating_add(1);
            runtime.last_recovery_attempt = Some(Instant::now());
            return Err(error.clone());
        }
        result.map(Some)
    }

    fn current_descriptor(&self) -> Result<Option<HostDescriptor>, String> {
        if let Some(descriptor) = self
            .runtime
            .lock()
            .map_err(|error| error.to_string())?
            .descriptor
            .clone()
        {
            return Ok(Some(descriptor));
        }
        read_descriptor(&self.data_dir)
    }

    fn ensure_host(&self) -> Result<HostDescriptor, String> {
        if let Some(descriptor) = self.current_descriptor()?
            && send_request(
                &descriptor,
                HostRequest::Status {
                    token: descriptor.token.clone(),
                },
            )
            .is_ok()
        {
            self.runtime
                .lock()
                .map_err(|error| error.to_string())?
                .descriptor = Some(descriptor.clone());
            return Ok(descriptor);
        }

        let (crash_restart_attempts, start_minimized) = {
            let runtime = self.runtime.lock().map_err(|error| error.to_string())?;
            (runtime.crash_restart_attempts, runtime.start_minimized)
        };
        let token = uuid::Uuid::new_v4().to_string();
        let executable = std::env::current_exe()
            .map_err(|error| format!("Could not locate Pivot.exe: {error}"))?;
        let mut command = Command::new(executable);
        command
            .arg(HOST_ARGUMENT)
            .arg(&token)
            .arg(&self.data_dir)
            .arg(std::process::id().to_string())
            .arg(crash_restart_attempts.to_string())
            .arg(if start_minimized { "1" } else { "0" })
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
            .spawn()
            .map_err(|error| format!("Could not start Pivot's routing host: {error}"))?;

        let started = Instant::now();
        while started.elapsed() < START_TIMEOUT {
            if let Some(descriptor) = read_descriptor(&self.data_dir)?
                && descriptor.token == token
                && send_request(
                    &descriptor,
                    HostRequest::Status {
                        token: descriptor.token.clone(),
                    },
                )
                .is_ok()
            {
                self.runtime
                    .lock()
                    .map_err(|error| error.to_string())?
                    .descriptor = Some(descriptor.clone());
                return Ok(descriptor);
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Err("Pivot's routing host did not start within five seconds.".to_owned())
    }
}

fn response_status(response: HostResponse) -> Result<VirtualRoutingStatus, String> {
    match response {
        HostResponse::Status { status } => Ok(*status),
        HostResponse::Error { message } => Err(message),
        HostResponse::ShuttingDown => Err("Pivot's routing host is shutting down.".to_owned()),
    }
}

fn descriptor_path(data_dir: &Path) -> PathBuf {
    data_dir.join("runtime").join("routing-host.json")
}

fn read_descriptor(data_dir: &Path) -> Result<Option<HostDescriptor>, String> {
    let path = descriptor_path(data_dir);
    if !path.exists() {
        return Ok(None);
    }
    serde_json::from_slice(&fs::read(path).map_err(|error| error.to_string())?)
        .map(Some)
        .map_err(|error| error.to_string())
}

fn send_request(descriptor: &HostDescriptor, request: HostRequest) -> Result<HostResponse, String> {
    let address = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::LOCALHOST, descriptor.port));
    let mut stream = TcpStream::connect_timeout(&address, CONNECT_TIMEOUT)
        .map_err(|error| format!("Routing host is unavailable: {error}"))?;
    stream
        .set_read_timeout(Some(START_TIMEOUT))
        .map_err(|error| error.to_string())?;
    stream
        .set_write_timeout(Some(START_TIMEOUT))
        .map_err(|error| error.to_string())?;
    serde_json::to_writer(&mut stream, &request).map_err(|error| error.to_string())?;
    stream.write_all(b"\n").map_err(|error| error.to_string())?;
    stream.flush().map_err(|error| error.to_string())?;
    let mut response = String::new();
    BufReader::new(stream)
        .take(MAX_MESSAGE_BYTES)
        .read_line(&mut response)
        .map_err(|error| error.to_string())?;
    serde_json::from_str(&response).map_err(|error| error.to_string())
}

pub fn host_arguments() -> Option<(String, PathBuf, u32, u8, bool)> {
    let mut arguments = std::env::args_os();
    let _executable = arguments.next()?;
    if arguments.next()?.to_str()? != HOST_ARGUMENT {
        return None;
    }
    Some((
        arguments.next()?.to_str()?.to_owned(),
        PathBuf::from(arguments.next()?),
        arguments.next()?.to_str()?.parse().ok()?,
        arguments.next()?.to_str()?.parse().ok()?,
        arguments.next()?.to_str()? == "1",
    ))
}

pub fn run_host(
    token: String,
    data_dir: PathBuf,
    desktop_process_id: u32,
    crash_restart_attempts: u8,
    start_minimized: bool,
) -> Result<(), String> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .map_err(|error| format!("Could not bind routing host IPC: {error}"))?;
    listener
        .set_nonblocking(true)
        .map_err(|error| error.to_string())?;
    let port = listener
        .local_addr()
        .map_err(|error| error.to_string())?
        .port();
    let path = descriptor_path(&data_dir);
    fs::create_dir_all(
        path.parent()
            .ok_or_else(|| "Routing host path has no parent.".to_owned())?,
    )
    .map_err(|error| error.to_string())?;
    let descriptor = HostDescriptor {
        process_id: std::process::id(),
        port,
        token: token.clone(),
    };
    fs::write(
        &path,
        serde_json::to_vec(&descriptor).map_err(|error| error.to_string())?,
    )
    .map_err(|error| error.to_string())?;

    let state = VirtualRoutingState::local_host_state(data_dir);
    let executable = std::env::current_exe().map_err(|error| error.to_string())?;
    let mut watched_process_id = desktop_process_id;
    let mut restart_limit = crash_restart_attempts.min(10);
    let mut restart_minimized = start_minimized;
    let mut restart_count = 0_u8;
    let mut watched_since = Instant::now();
    let mut process_checked_at = Instant::now();
    let mut shutdown = false;
    while !shutdown {
        let accepted = match listener.accept() {
            Ok(accepted) => Some(accepted),
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => None,
            Err(error) => return Err(error.to_string()),
        };
        let Some((mut stream, _)) = accepted else {
            if process_checked_at.elapsed() >= Duration::from_millis(500) {
                process_checked_at = Instant::now();
                if process_is_running(watched_process_id) {
                    if watched_since.elapsed() >= Duration::from_secs(60) {
                        restart_count = 0;
                    }
                } else if restart_count < restart_limit {
                    std::thread::sleep(Duration::from_secs(1));
                    let mut command = Command::new(&executable);
                    command
                        .stdin(std::process::Stdio::null())
                        .stdout(std::process::Stdio::null())
                        .stderr(std::process::Stdio::null());
                    use std::os::windows::process::CommandExt;
                    command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
                    if restart_minimized {
                        command.arg("--minimized");
                    }
                    if let Ok(child) = command.spawn() {
                        watched_process_id = child.id();
                        watched_since = Instant::now();
                        restart_count = restart_count.saturating_add(1);
                    } else {
                        restart_count = restart_count.saturating_add(1);
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        };
        stream
            .set_read_timeout(Some(START_TIMEOUT))
            .map_err(|error| error.to_string())?;
        let mut request = String::new();
        BufReader::new(stream.try_clone().map_err(|error| error.to_string())?)
            .take(MAX_MESSAGE_BYTES)
            .read_line(&mut request)
            .map_err(|error| error.to_string())?;
        let response = match serde_json::from_str::<HostRequest>(&request) {
            Ok(HostRequest::Status { token: supplied }) if supplied == token => {
                HostResponse::Status {
                    status: Box::new(
                        state
                            .status
                            .lock()
                            .map(|status| status.clone())
                            .unwrap_or_default(),
                    ),
                }
            }
            Ok(HostRequest::Start {
                token: supplied,
                configuration,
            }) if supplied == token => {
                match crate::start_local_routing_configuration(*configuration, &state) {
                    Ok(status) => HostResponse::Status {
                        status: Box::new(status),
                    },
                    Err(message) => HostResponse::Error { message },
                }
            }
            Ok(HostRequest::Configure {
                token: supplied,
                desktop_process_id,
                crash_restart_attempts,
                start_minimized,
            }) if supplied == token => {
                if desktop_process_id != watched_process_id {
                    restart_count = 0;
                }
                watched_process_id = desktop_process_id;
                watched_since = Instant::now();
                restart_limit = crash_restart_attempts.min(10);
                restart_minimized = start_minimized;
                HostResponse::Status {
                    status: Box::new(
                        state
                            .status
                            .lock()
                            .map(|status| status.clone())
                            .unwrap_or_default(),
                    ),
                }
            }
            Ok(HostRequest::Stop { token: supplied }) if supplied == token => {
                match crate::stop_virtual_routing_local(&state) {
                    Ok(()) => HostResponse::Status {
                        status: Box::new(
                            state
                                .status
                                .lock()
                                .map(|status| status.clone())
                                .unwrap_or_default(),
                        ),
                    },
                    Err(message) => HostResponse::Error { message },
                }
            }
            Ok(HostRequest::Shutdown { token: supplied }) if supplied == token => {
                let _ = crate::stop_virtual_routing_local(&state);
                shutdown = true;
                HostResponse::ShuttingDown
            }
            Ok(_) => HostResponse::Error {
                message: "Routing host authentication failed.".to_owned(),
            },
            Err(error) => HostResponse::Error {
                message: format!("Invalid routing host request: {error}"),
            },
        };
        serde_json::to_writer(&mut stream, &response).map_err(|error| error.to_string())?;
        stream.write_all(b"\n").map_err(|error| error.to_string())?;
        let _ = stream.flush();
    }
    let _ = fs::remove_file(path);
    Ok(())
}

fn process_is_running(process_id: u32) -> bool {
    use windows::Win32::{
        Foundation::{CloseHandle, WAIT_TIMEOUT},
        System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject},
    };
    let Ok(process) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, process_id) }) else {
        return false;
    };
    let result = unsafe { WaitForSingleObject(process, 0) };
    let _ = unsafe { CloseHandle(process) };
    result == WAIT_TIMEOUT
}
