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

A `tcp://` connection is not encrypted, so do not open such a port to the internet. Use one of
these ways.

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

### TLS in WeeChat

WeeChat can encrypt the relay itself. On the server, make a certificate:

```sh
mkdir -p ~/.config/weechat/tls
cd ~/.config/weechat/tls
openssl req -nodes -newkey rsa:2048 -keyout relay.pem -x509 -days 365 -out relay.pem
```

Then load it and make the relay in WeeChat:

```
/relay tlscertkey
/relay add tls.weechat 9001
```

The relay address is `tls://chat.example.org:9001`. No known authority signed this certificate, so
`tjattui setup` shows its SHA-256 fingerprint and asks for your yes. Compare it with the output of
this command on the server:

```sh
openssl x509 -noout -fingerprint -sha256 -in ~/.config/weechat/tls/relay.pem
```

The setup saves the fingerprint as `tls_fingerprint` in `config.toml`. From then on tjattui accepts
only this certificate, also after its last day. If you make a new one, run `tjattui setup` again.

A certificate of a known authority, such as Let's Encrypt, needs no fingerprint. Then do not set
`tls_fingerprint`, because the certificate changes at each renewal.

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
| `tcp://...`, `tls://...`, `ws://...`, `wss://...` | the same address |
| `http://...` | `ws://...` |
| `https://...` | `wss://...` |

Use `tcp://` for a relay port that you reach directly, and `tls://` if the relay was made with
`tls.`. Use `ws://` or `wss://` when a web server or a proxy is in front of the relay.

## Password options

- The password goes out as a salted hash (PBKDF2 or SHA-2), if `relay.network.password_hash_algo`
  allows one. The default `*` does. With `plain` only, it goes out as plain text.
- TOTP (`relay.network.totp_secret`) is not supported.

## Reactions of others

WeeChat drops the IRCv3 reactions that others send. One trigger hands them to tjattui. tjattui adds
it only when you say yes in `tjattui setup` or turn on `reactions of others` in F1 (messages). To
add it by hand, give this command in WeeChat:

```
/trigger addreplace tjattui signal "*,irc_in2_tagmsg" "${tg_signal_data} =~ [+]draft/(un)?react=" "" "/buffer add tjattui;/buffer hide core.tjattui;/print -buffer core.tjattui -tags no_log,notify_none ${tg_signal} ${tg_signal_data}"
```

- The trigger prints each reaction as a line in the hidden buffer `tjattui`. It runs nothing that
  others write.
- It sees only the reactions that come after it was added.
- To remove it, turn the row in F1 off, or give `/trigger del tjattui` in WeeChat.
- Without it you can still send reactions.
- A network can block reactions, as Libera.Chat does (`CLIENTTAGDENY`). There tjattui sends the text
  `nick: 👍`, which each client shows.

If the connection fails, see [Troubleshooting](troubleshooting.md).
