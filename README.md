# SylixOS ARM64 Rust 工具链

面向 SylixOS ARM64 (`aarch64-unknown-sylixos`) 用户态的独立 Rust 交叉编译工具链，零改动兼容只读 SylixOS Base（已验证 `ecs365` 与 `ecs390`）。

## 前置依赖

- 宿主机：`x86_64-unknown-linux-gnu`
- 官方交叉编译器：`aarch64-sylixos-elf-*`
- 只读 SylixOS Base 目录（Release 版 `libsylixos` 与 `libcextern`）
- `python3`

## 安装与使用

```bash
sha256sum -c rust-sylixos-aarch64-x86_64-linux.tar.gz.sha256
tar -xzf rust-sylixos-aarch64-x86_64-linux.tar.gz -C /opt
rustup toolchain link sylixos /opt/aarch64-unknown-sylixos-toolchain
```

不使用 `rustup` 时，将 `/opt/aarch64-unknown-sylixos-toolchain/bin` 加入 `PATH`。

纯 `std` 项目可直接构建：

```bash
export SYLIXOS_BASE=/path/to/sylixos-base
cargo +sylixos build --target aarch64-unknown-sylixos --release
```

第三方生态 crate 尚未合入上游时，参考 `crates/patch-crates-io.toml` 添加 `[patch.crates-io]`（`aarch64-sylixos-elf-gcc` 不在默认位置时设置 `SYLIXOS_CC`）。

## 源码复现与校验入口

将 `libc/` 与 `rust/`（含 `rust/library/backtrace`）检出至 `patches/BASE_REVS.txt` 记录的基准 commit 后，按顺序执行（参数详见各自 `--help`）：

```bash
bash tools/setup-source.sh
SYLIXOS_BASE=/path/to/sylixos-base bash tools/build-toolchain.sh
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/check-elf.py <elf>
SYLIXOS_BASE=/path/to/sylixos-base python3 tools/abi-probe/run.py
python3 tools/check-repo.py
```

## 运行期边界

- **带 `std` 的 `cdylib` 禁 `dlclose`**：`cdylib` 含 `std` 全局状态与模拟 TLS，可 `dlopen`/`dlsym`，进程运行期禁止调用 `dlclose`。
- **`AF_UNIX` 行为差异**：SylixOS 下 `SO_RCVTIMEO`/`SO_SNDTIMEO`、`MSG_PEEK` 与 vectored I/O 语义与 Linux 不一致，业务代码应避免依赖这些边界行为。
- **`VPROC_EXIT_FORCE=0` 线程收口**：默认模式下 `main` 返回时若有未退出的后台线程可能阻塞进程结束；先解析 CLI 参数，再构造并在退出前关闭异步运行时与工作线程。
- **无 `fork()` 与 `pre_exec`**：`fork()` 返回 `ENOSYS`；`std::process::Command` 基于 `posix_spawn` 实现，`CommandExt::pre_exec` 返回 `ErrorKind::Unsupported`。
