# knust-cli

The `knust` command: discover KNX/IP gateways, read, write or monitor
group addresses on the KNX bus, and write keyrings for secure tunnels. It is built on the
[knust](https://crates.io/crates/knust) library.

```sh
cargo install knust-cli

knust scan --local-ip 192.168.1.50
knust group read 1/2/3 --type temperature --gateway 192.168.1.100
knust group write 1/2/4 on --gateway 192.168.1.100
knust group monitor --filter '1/2/*' --gateway 192.168.1.100
knust keyring --tunnel-address 1.0.251 --host 1.0.250 -o tunnel.knxkeys
```

Group commands accept `KNX_GATEWAY` and `KNX_LOCAL_IP` as defaults. When the
gateway is omitted, discovery must find exactly one compatible gateway. Use
`--tcp` for TCP tunneling. An untyped write accepts `on` or `off`, an integer
from 0 to 63, or hex octets such as `0x01`.

`knust keyring` writes a signed `.knxkeys` keyring for one KNX IP Secure
tunnel, readable by ETS, xknx and knust. The keyring password, user password
and device authentication password come from `--keyring-password`,
`--user-password` and `--device-auth-password` or from `KNX_KEYRING_PASSWORD`,
`KNX_TUNNEL_PASSWORD` and `KNX_DEVICE_AUTH_PASSWORD`. Missing ones are
generated and printed once to standard error.

Licensed under the MIT license.
