# Connect to a relay

tjattui is a client of WeeChat, so it needs a relay of the type `weechat`. A relay of the type
`api` or `irc` does not work. The [README](../README.md#quick-start) has the commands that make
one. This page tells you how to reach it.

## WeeChat on the same machine

The relay of the quick start listens on all network interfaces. To let it listen only on this
machine, make it again:

```
/set relay.network.bind_address 127.0.0.1
/relay del weechat
/relay add ipv4.weechat 9000
```

The `ipv4.` part is necessary, because WeeChat does not bind an IPv6 relay to `127.0.0.1`. The
option is for all relays of this WeeChat.

Then start `tjattui` and press Enter at the address. The setup reads the port from the
`relay.conf` of WeeChat.

## WeeChat on a server

tjattui sends the password as plain text, and it has no TLS over `tcp://`. So do not open the
relay port to the internet. Use one of these ways.

### SSH tunnel

This is the simplest way when you can log in to the server with SSH. Let the relay listen only on
the server itself, with the three commands above. Then give this command on your own machine:

```sh
ssh -N -L 9000:127.0.0.1:9000 you@chat.example.org
```

The relay address is now `tcp://127.0.0.1:9000`. SSH encrypts the connection.

### VPN or private network

A `tcp://` address is fine over a VPN such as WireGuard or Tailscale:
`tcp://<address in the VPN>:9000`.

### TLS proxy

Put a web server with a certificate in front of the relay, and use its `wss://` address. The relay
speaks WebSocket on the path `/weechat`. With [Caddy](https://caddyserver.com):

```
weechat.example.org {
	reverse_proxy /weechat 127.0.0.1:9000
}
```

The relay address is `wss://weechat.example.org/weechat`.

## Address forms

| You type | tjattui uses |
| --- | --- |
| `chat.example.org` | `tcp://chat.example.org:9000` |
| `chat.example.org:9001` | `tcp://chat.example.org:9001` |
| `tcp://...`, `ws://...`, `wss://...` | the same address |
| `http://...` | `ws://...` |
| `https://...` | `wss://...` |

Use `tcp://` for a relay port that you reach directly. Use `ws://` or `wss://` when a web
server or a proxy is in front of the relay.

## Password options

- `relay.network.password_hash_algo` must allow `plain`. The default `*` does.
- TOTP (`relay.network.totp_secret`) is not supported.

If the connection fails, see [Troubleshooting](troubleshooting.md).
