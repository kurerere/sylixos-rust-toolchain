# SylixOS 生态 crate 适配目录

本目录存放面向 `aarch64-unknown-sylixos` 补齐 `target_os = "sylixos"` 支持的第三方 crate 源码，供外部项目通过 `[patch.crates-io]` 引用。完整模板见 [patch-crates-io.toml](./patch-crates-io.toml)，按实际依赖裁剪未使用的条目即可。

| crate | 版本 | 目录 | SylixOS 适配内容 |
|---|---|---|---|
| `libc` | `0.2.192` | `../libc` | SylixOS POSIX / 内核符号、类型与常量定义 |
| `cc` | `1.16.0` | `cc` | 识别 `aarch64-unknown-sylixos` 交叉编译器与目标特性 |
| `getrandom` | `0.2.15` / `0.3.3` / `0.4.4` | `getrandom-0.2` / `0.3` / `0.4` | 接入 SylixOS 随机源与 `__errno` |
| `socket2` | `0.6.7` | `socket2` | 补齐 `target_os = "sylixos"` socket 选项与非阻塞/CLOEXEC 标志处理 |
| `mio` | `1.2.6` | `mio` | `poll` 选择器、`eventfd` 唤醒器与 TCP/UDS 非阻塞封装 |
| `tokio` | `1.55.1` | `tokio` | Unix 凭据等 `target_os = "sylixos"` 条件编译分支 |
| `parking_lot_core` | `0.9.12` | `parking_lot_core` | 基于 `API_VutexPendEx` / `API_VutexPostEx` 的原生 `ThreadParker`，规避 SylixOS `fastlock` `pthread_cond_timedwait` 忽略 `CLOCK_MONOTONIC` 导致超时忙等 |
| `num_cpus` | `1.17.0` | `num_cpus` | 通过 `libc::sysconf(libc::_SC_NPROCESSORS_ONLN)` 返回实际在线核心数（避免回退恒定返回 `1`，与 `std::thread::available_parallelism()` 一致） |

## 实测已直接兼容（无需补丁）的常用生态 crate

基于 `tests/realworld-app` 验证，以下 crate 可直接从 crates.io 编译链接到 `aarch64-unknown-sylixos`（底层自动复用上述补丁）：

- Web / HTTP：`axum 0.8`、`hyper 1`、`hyper-util 0.1`、`http 1`、`http-body-util 0.1`、`tower 0.5`、`bytes 1`
- 并发与工具：`parking_lot 0.12`、`rand 0.9`、`regex 1`、`clap 4`、`serde 1`、`serde_json 1`
- 日志：`tracing 0.1`、`tracing-subscriber 0.3`
