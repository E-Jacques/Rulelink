---
title: Remote configuration reference
description: Find the type, default, accepted values and an example for each key of the remote section.
sidebar:
  label: Remote
---

# Remote configuration reference

The `[remote]` section names the [Remote](../../remote/README.md) that holds the Rules, their prefix and the levels of the Findings of the project. It is optional. With it, `[source]`, `rules.prefix` and `[check.levels]` are errors.

| Key       | Type   | Required | Default |
| --------- | ------ | -------- | ------- |
| `url`     | string | yes      | none    |
| `tenant`  | string | yes      | none    |
| `project` | string | yes      | none    |

```toml
[remote]
url = "https://rules.acme.io"
tenant = "acme"
project = "payments"
```

## remote.url

The address of the Remote.

- **Type:** string
- **Required:** yes
- **Accepted values:** an `https://` URL with a host and no query or fragment, such as `https://rules.acme.io`. A path is kept: `https://acme.io/rules`. `http://` is accepted only for `localhost`, `127.0.0.1` and `[::1]`.

```toml
url = "https://rules.acme.io"
```

## remote.tenant

The organisation the Remote serves.

- **Type:** string
- **Required:** yes
- **Accepted values:** letters, digits, `-`, `_` and `.`, 1 to 64 characters.

```toml
tenant = "acme"
```

## remote.project

The project of the Tenant whose Rules this repository uses.

- **Type:** string
- **Required:** yes
- **Accepted values:** letters, digits, `-`, `_` and `.`, 1 to 64 characters.

```toml
project = "payments"
```

## Related

- [Overview](README.md)
- [Set up a Remote](../../remote/README.md)
- [Remote contract](../../remote/contract.md)
