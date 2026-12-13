use std::process::Command;

#[test]
fn invalid_group_values_fail_before_connecting() {
    let output = Command::new(env!("CARGO_BIN_EXE_knust"))
        .args(["group", "write", "1/2/3", "64", "--gateway", "0.0.0.0:0"])
        .output()
        .expect("Command::new(env!(\"CARGO_BIN_EXE_knust\")) .args... should succeed");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("6-bit integer"));
}

#[test]
fn scan_rejects_invalid_timeouts() {
    for value in ["0", "-1", "inf", "NaN"] {
        let output = Command::new(env!("CARGO_BIN_EXE_knust"))
            .args(["scan", &format!("--timeout={value}")])
            .output()
            .expect("Command::new(env!(\"CARGO_BIN_EXE_knust\")) .args... should succeed");
        assert_eq!(output.status.code(), Some(2));
        assert!(String::from_utf8_lossy(&output.stderr).contains("positive number of seconds"));
    }
}

#[tokio::test]
async fn scan_discovers_a_knust_server() {
    use knust::transport::TunnelServer;
    use std::net::Ipv4Addr;

    let server = TunnelServer::bind(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        "1.1.241"
            .parse::<knust::protocol::address::IndividualAddress>()
            .expect("\"1.1.241\".parse() should succeed"),
    )
    .await
    .expect("TunnelServer::bind(\"127.0.0.1:0\".parse().expect... should succeed");
    server
        .enable_multicast_discovery(Ipv4Addr::LOCALHOST)
        .expect("server .enable_multicast_discovery(Ipv4Addr::LO... should succeed");
    let output = tokio::task::spawn_blocking(|| {
        Command::new(env!("CARGO_BIN_EXE_knust"))
            .args(["scan", "--local-ip", "127.0.0.1", "--timeout", "0.5"])
            .output()
            .expect("Command::new(env!(\"CARGO_BIN_EXE_knust\")) .args... should succeed")
    })
    .await
    .expect("tokio::task::spawn_blocking(|| { Command::new(e... should succeed");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout =
        String::from_utf8(output.stdout).expect("String::from_utf8(output.stdout) should succeed");
    assert!(
        stdout.contains(&format!("1.1.241 {}", server.local_addr())),
        "{stdout}"
    );
    server.shutdown();
}

#[tokio::test]
async fn group_commands_exchange_telegram_values_with_a_knust_server() {
    use knust::protocol::{Address, Telegram, TelegramType};
    use knust::transport::TunnelServer;
    use std::time::Duration;
    use tokio::time;

    let server = TunnelServer::bind(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        "1.1.241"
            .parse::<knust::protocol::address::IndividualAddress>()
            .expect("\"1.1.241\".parse() should succeed"),
    )
    .await
    .expect("TunnelServer::bind(\"127.0.0.1:0\".parse().expect... should succeed");
    let group = "1/2/3".parse().expect("\"1/2/3\".parse() should succeed");
    let mut traffic = server.subscribe();

    let invoke = |arguments: &[&str]| {
        let arguments: Vec<_> = arguments.iter().map(ToString::to_string).collect();
        let gateway = server.local_addr().to_string();
        tokio::task::spawn_blocking(move || {
            Command::new(env!("CARGO_BIN_EXE_knust"))
                .args(["group", "--gateway", &gateway])
                .args(arguments)
                .output()
                .expect("Command::new(env!(\"CARGO_BIN_EXE_knust\")) .args... should succeed")
        })
    };
    let write = invoke(&["write", "1/2/3", "0x01"]);
    let received = time::timeout(Duration::from_secs(3), traffic.recv())
        .await
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed")
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed");
    assert_eq!(received.destination, Address::Group(group));
    assert_eq!(received.telegram_type, TelegramType::GroupValueWrite);
    assert_eq!(received.payload, [1]);
    assert!(!received.compact_payload);
    let write = time::timeout(Duration::from_secs(5), write)
        .await
        .expect("time::timeout(Duration::from_secs(5), write) .a... should succeed")
        .expect("time::timeout(Duration::from_secs(5), write) .a... should succeed");
    assert!(
        write.status.success(),
        "{}",
        String::from_utf8_lossy(&write.stderr)
    );

    let read = invoke(&["read", "1/2/3", "--tcp"]);
    let received = time::timeout(Duration::from_secs(3), traffic.recv())
        .await
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed")
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed");
    assert_eq!(received.destination, Address::Group(group));
    assert_eq!(received.telegram_type, TelegramType::GroupValueRead);
    let mut response = Telegram::group_write(group, vec![1]);
    response.telegram_type = TelegramType::GroupValueResponse;
    response.compact_payload = false;
    server
        .send(response)
        .await
        .expect("server.send(response).await should succeed");
    let read = time::timeout(Duration::from_secs(5), read)
        .await
        .expect("time::timeout(Duration::from_secs(5), read) .await should succeed")
        .expect("time::timeout(Duration::from_secs(5), read) .aw... should succeed");
    assert!(
        read.status.success(),
        "{}",
        String::from_utf8_lossy(&read.stderr)
    );
    assert_eq!(
        String::from_utf8(read.stdout)
            .expect("String::from_utf8(read.stdout) should succeed")
            .trim(),
        "0x01"
    );

    let write = invoke(&["write", "1/2/3", "--type", "temperature", "-2.5", "--tcp"]);
    let received = time::timeout(Duration::from_secs(3), traffic.recv())
        .await
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed")
        .expect("time::timeout(Duration::from_secs(3), traffic.r... should succeed");
    let dpt: knust::protocol::dpt::DptType =
        "9.001".parse().expect("\"9.001\".parse() should succeed");
    assert_eq!(
        received.payload,
        dpt.parse("-2.5")
            .expect("dpt.parse(\"-2.5\") should succeed")
    );
    let write = time::timeout(Duration::from_secs(5), write)
        .await
        .expect("time::timeout(Duration::from_secs(5), write) .a... should succeed")
        .expect("time::timeout(Duration::from_secs(5), write) .a... should succeed");
    assert!(
        write.status.success(),
        "{}",
        String::from_utf8_lossy(&write.stderr)
    );
    server.shutdown();
}

#[cfg(unix)]
#[tokio::test]
async fn monitor_filters_group_telegrams_and_disconnects_on_interrupt() {
    use knust::protocol::Telegram;
    use knust::transport::TunnelServer;
    use std::process::Stdio;
    use std::time::Duration;
    use tokio::io::{AsyncBufReadExt, BufReader};
    use tokio::time;

    let server = TunnelServer::bind(
        "127.0.0.1:0"
            .parse()
            .expect("\"127.0.0.1:0\".parse() should succeed"),
        "1.1.241"
            .parse::<knust::protocol::address::IndividualAddress>()
            .expect("\"1.1.241\".parse() should succeed"),
    )
    .await
    .expect("TunnelServer::bind(\"127.0.0.1:0\".parse().expect... should succeed");
    let mut monitor = tokio::process::Command::new(env!("CARGO_BIN_EXE_knust"))
        .args([
            "group",
            "monitor",
            "--gateway",
            &server.local_addr().to_string(),
            "--filter",
            "1/2/1-3",
        ])
        .stdout(Stdio::piped())
        .kill_on_drop(true)
        .spawn()
        .expect("tokio::process::Command::new(env!(\"CARGO_BIN_EX... should succeed");
    let mut output = BufReader::new(
        monitor
            .stdout
            .take()
            .expect("monitor.stdout.take() should succeed"),
    )
    .lines();
    time::timeout(Duration::from_secs(2), async {
        while server.client_count().await != 1 {
            time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("time::timeout(Duration::from_secs(2), async { w... should succeed");

    server
        .send(Telegram::group_write(
            "1/2/4".parse().expect("\"1/2/4\".parse() should succeed"),
            vec![0],
        ))
        .await
        .expect("server .send(Telegram::group_write(\"1/2/4\".pars... should succeed");
    server
        .send(Telegram::group_write(
            "1/2/3".parse().expect("\"1/2/3\".parse() should succeed"),
            vec![1],
        ))
        .await
        .expect("server .send(Telegram::group_write(\"1/2/3\".pars... should succeed");
    let line = time::timeout(Duration::from_secs(2), output.next_line())
        .await
        .expect("time::timeout(Duration::from_secs(2), output.ne... should succeed")
        .expect("time::timeout(Duration::from_secs(2), output.ne... should succeed")
        .expect("time::timeout(Duration::from_secs(2), output.ne... should succeed");
    assert!(line.contains("1/2/3 | 1"), "{line}");

    let signal = tokio::process::Command::new("kill")
        .args([
            "-INT",
            &monitor
                .id()
                .expect("monitor.id() should succeed")
                .to_string(),
        ])
        .status()
        .await
        .expect("tokio::process::Command::new(\"kill\") .args([\"-I... should succeed");
    assert!(signal.success());
    let status = time::timeout(Duration::from_secs(5), monitor.wait())
        .await
        .expect("time::timeout(Duration::from_secs(5), monitor.w... should succeed")
        .expect("time::timeout(Duration::from_secs(5), monitor.w... should succeed");
    assert_eq!(status.code(), Some(130));
    assert_eq!(server.client_count().await, 0);
    server.shutdown();
}

#[test]
fn keyring_is_signed_with_the_given_password_and_reports_generated_ones() {
    let keyring_password = knust::security::generate_password();
    let output = Command::new(env!("CARGO_BIN_EXE_knust"))
        .args([
            "keyring",
            "--tunnel-address",
            "1.0.251",
            "--host",
            "1.0.250",
        ])
        .env("KNX_KEYRING_PASSWORD", &keyring_password)
        .env_remove("KNX_TUNNEL_PASSWORD")
        .env_remove("KNX_DEVICE_AUTH_PASSWORD")
        .output()
        .expect("knust keyring runs");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );

    let parsed =
        knust::config::KeyringParser::parse_bytes_with_password(&output.stdout, &keyring_password)
            .expect("keyring verifies with the given password");
    assert_eq!(parsed.interfaces.len(), 1);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("user password = "), "{stderr}");
    assert!(!stderr.contains("keyring password"), "{stderr}");
}
