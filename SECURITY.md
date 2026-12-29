# Security

## Report a problem

Please do not open a public issue. On this repository's
[Security page](https://github.com/tejakota/vieww_prod/security), choose
**Report a vulnerability**. Only the maintainers can see what you send.

Say which version, which platform and how to make it happen. If the button is
not there, open an issue that asks for a private way to reach us and gives no
details.

vieww has one maintainer, so there is no promised response time. You will be
told when a fix is out, and credited in the changelog unless you would rather
not be.

## Supported versions

Only the latest release gets fixes. Before 1.0 there are no back-ports.

## What to know when you build on vieww

- **Plugins are not sandboxed.** A plugin loaded with
  `vieww_plugin::PluginRegistry` runs with everything your application can do.
  `spawn_sandboxed` puts it in a process of its own, which contains crashes and
  not malice ([why](vieww_base/docs/plugin-sandbox-adr.md)).
- **HTTPS is a feature you turn on.** `vieww-network` refuses `https://` until
  its `tls` feature is enabled.
- **The update channel trusts its signature, not its connection.** Keep the
  signing key out of the repository and off build machines you do not control.
