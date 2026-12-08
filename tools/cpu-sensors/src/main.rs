// No console window: the scheduled task of "Start CPU sensors automatically" starts the helper in the user's
// session, where a console program gets a window of its own. Output still reaches a parent that redirects it
// (the self-test).
#![windows_subsystem = "windows"]

#[cfg(windows)]
mod clr;
#[cfg(windows)]
mod sensors;
#[cfg(windows)]
mod server;

#[cfg(windows)]
fn main() -> std::process::ExitCode {
    match run() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("{error:#}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn run() -> anyhow::Result<std::process::ExitCode> {
    use anyhow::ensure;
    use std::process::ExitCode;

    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|value| {
            value
                .into_string()
                .map_err(|_| anyhow::anyhow!("Arguments must be valid Unicode"))
        })
        .collect::<anyhow::Result<_>>()?;
    if args == ["--self-test"] {
        let apartment = clr::Apartment::new()?;
        let sensors = sensors::Sensors::new(&apartment)?;
        let version = sensors.self_test()?;
        println!(
            "{}",
            serde_json::json!({
                "status": "self_test_ok",
                "library": version,
                "pipe": server::pipe_name("S-1-5-21-1-2-3-1001"),
                "host": "rust-clr",
                "driver": "PawnIO",
            })
        );
        return Ok(ExitCode::SUCCESS);
    }
    let [command, name, sid] = args.as_slice() else {
        eprintln!("Usage: opengg-cpu-sensors --self-test | --serve <pipe-name> <owner-sid>");
        return Ok(ExitCode::from(2));
    };
    if command != "--serve" {
        return Ok(ExitCode::from(2));
    }
    let sid = server::canonical_sid(sid)?;
    ensure!(
        *name == server::pipe_name(&sid),
        "Pipe name does not match its owner SID"
    );
    let Some(_instance) = server::Instance::acquire(name)? else {
        return Ok(ExitCode::SUCCESS);
    };
    let mut server = server::Server::start(name, &sid)?;
    if !server::is_administrator()? {
        return failure(
            &server,
            "administrator_required",
            "Enable CPU sensors to approve the sensor helper through UAC.",
        );
    }
    // Only this administrator-checked path can reach Computer.Open and the installed PawnIO driver.
    // The GUI retains responsibility for asking consent before requesting elevation.
    let result = sample(&mut server);
    match result {
        Ok(code) => Ok(code),
        Err(error) => failure(&server, "sensor_error", &format!("{error:#}")),
    }
}

#[cfg(windows)]
fn sample(server: &mut server::Server) -> anyhow::Result<std::process::ExitCode> {
    let apartment = clr::Apartment::new()?;
    let mut sensors = sensors::Sensors::new(&apartment)?;
    if let Some(detail) = sensors.driver_requirement()? {
        return failure(server, "driver_unavailable", &detail);
    }
    sensors.open()?;
    while !server.idle()? {
        let (status, detail, readings) = sensors.sample()?;
        server.publish(&status, &detail, readings)?;
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    Ok(std::process::ExitCode::SUCCESS)
}

#[cfg(windows)]
fn failure(server: &server::Server, status: &str, detail: &str) -> anyhow::Result<std::process::ExitCode> {
    server.publish(status, detail, vec![])?;
    // Keep the diagnostic available briefly before disconnecting waiting clients.
    std::thread::sleep(std::time::Duration::from_secs(3));
    Ok(std::process::ExitCode::FAILURE)
}

#[cfg(not(windows))]
fn main() -> std::process::ExitCode {
    eprintln!("The CPU sensor helper requires Windows.");
    std::process::ExitCode::FAILURE
}
