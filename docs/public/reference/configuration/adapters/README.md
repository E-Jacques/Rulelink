---
title: Built-in adapters
description: Find the built-in adapters you can choose in rulelink.toml and the page of each one.
sidebar:
  label: All adapters
---

# Built-in adapters

A Storage adapter reads and writes your Rules. You choose one with `kind` in the [`[source]`](../source.md) section. Each adapter adds its own keys to that section.

## Built-in adapters

| Adapter         | `source.kind` | What it does                       |
| --------------- | ------------- | ---------------------------------- |
| [JSON](json.md) | `"json"`      | Keeps your Rules in one JSON file. |
