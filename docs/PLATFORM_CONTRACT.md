# SylixOS Rust 工具链平台契约

本文档定义 SylixOS Rust 工具链的分层职责、双基线 ABI 边界、目标与宿主机支持矩阵、原语微基准基线，以及需在 SylixOS Base 侧根治的内核与 libc 改进项。

## 1. 四层职责边界

不引入独立的私有 `sylixos-compat` crate，也不注入拦截标准符号的通用 C shim 库。所有适配按职责落在以下四层：

| 层级 | 负责范围 | 禁止事项 | 典型归属 |
|---|---|---|---|
| **SylixOS Base**（内核 / `libvpmpdm.so` / `libcextern.so` / 交叉 GCC） | 系统调用语义、ELF 加载器、动态符号表、C 头文件、内存分配器、多路复用器与基础数学库 | 工具链仓库不修改只读上游 Base | `PT_TLS`、事件驱动 `epoll`、`dl_iterate_phdr`、`ptmalloc3` 对齐、`sys_realpath`、`posix_spawn` 截断 |
| **`crates/libc`**（公共 FFI 基座） | 与 C 头文件和动态库一致的类型、常量、函数签名；跨基线 ABI 桥接 shim；修正非互斥的 C 宏语义 | 严禁引入仅 3.9.0 存在的 `*at`/`AT_*` 符号；严禁靠豁免掩盖真实运行时 ABI 错位 | `kill`/`sigqueue`/`fgets`/`ttyname_r` 64 位包装；`WIFEXITED`/`WIFSIGNALED`/`WIFCONTINUED` 互斥定义 |
| **`std` PAL**（`patches/rust.patch` 与 `backtrace.patch`） | 目标规格、静态 `pre_link_args`、标准库平台实现与进程/文件系统/同步/分配语义兜底 | 不为测试 runner 修改 `library/test`；不把可收口到 `libc` 的通用宏差异留到上层重复修补 | `MIN_ALIGN=8`、`tgamma`/`tgammaf` 域检查、`posix_spawn` 与 `ExitStatus` 污染还原、`canonicalize`、`read_vectored` 回退、`vutex` futex、`dladdr` 符号化 |
| **生态补丁 crate**（`crates/` + `UPSTREAM.toml` + `patches/crates/`） | 针对第三方 crate 的最小平台适配、交叉构建脚本修正与预生成绑定 | 不直接丢弃上游基线；不引入对私有内部 crate 的依赖；多版本重复 crate 须保持补丁模板同步 | `cc`、交叉 `aws-lc-sys`/`ring`、`mio`/`socket2`/`rustix`/`nix`/`parking_lot_core`/`argmax`/`getrandom` |

说明：`parking_lot_core` 无法调用私有 `std::sys::sync::futex`，因此 `std` 与 `parking_lot_core` 各自保留约 100 行轻量 `API_VutexPendEx/PostEx` 包装，不为此构造私有中间 crate。

## 2. 双基线契约（3.6.5 LTS 与 3.9.0 ECS）

当前 `aarch64-unknown-sylixos` 产物默认面向 **SylixOS 3.6.5 LTS** 与 **SylixOS 3.9.0 ECS** 双基线单二进制通用，契约由三部分构成：

### 2.1 静态 ABI 与符号提供方约束

- **离线 ABI 全量校验（`tools/abi-probe/run.py`）**：
  - 覆盖 `crates/libc` 全部公开 API（类型大小/对齐/有符号性、结构体字段偏移/大小/有符号性、常量值与符号风险、含 `typedef` 追踪的 C 函数与静态变量签名、动态库符号存在性与 `FUNC`/`OBJ` 类型一致）。
  - 所有 `exemptions.json` 条目必须限定具体基线作用域，禁止通配豁免。
- **ELF 与符号提供方约束（`tools/check-elf.py`）**：
  - 按提供方拆分 `symbol.c`、`libcextern.so`、`libvpmpdm.so`。
  - **App（`ET_DYN` 含 `main`）**：须依赖 `libvpmpdm.so`，允许 `libcextern.so`，允许使用三方交集导出符号（双基线交集 8,647 符号）。
  - **`cdylib`（动态库）**：禁止 `DT_NEEDED libvpmpdm.so`，符号检查必须排除仅由 `libvpmpdm.so` 提供的符号（3.6.5 有 111 个、3.9.0 有 117 个，如 `environ`/`atof`/`ceil`/`isnan`）。
  - 统一禁止：`PT_TLS`、`PT_GNU_RELRO`、`PT_GNU_EH_FRAME`、`PT_INTERP`、可执行 `PT_GNU_STACK`、`DT_GNU_HASH`、`DT_RPATH`/`DT_RUNPATH`、`.gnu.version*`、ARM64 内联/外联 LSE 原子指令，以及未固定 `x0` 的 EL0 `mrs id_aa64{isar0,pfr0}_el1`。

### 2.2 3.6.5 LTS 与 3.9.0 ECS 实测差异

| 差异维度 | SylixOS 3.6.5 LTS | SylixOS 3.9.0 ECS | 工具链处理策略 |
|---|---|---|---|
| 导出符号规模 | 8,669（`sym_c` 7,864 / `vp` 332 / `ext` 833） | 9,215（`sym_c` 8,403 / `vp` 342 / `ext` 834） | 默认仅允许双基线交集 8,647 符号 |
| POSIX `*at` 族（14 函数 + 4 `AT_*` 宏） | 全部缺失 | `symbol.c` 全部导出，`s_fcntl.h` 定义 `AT_*` | 从 `libc`/`rustix`/`nix` 裁剪；`std` `Dir`/`remove_dir_all` 走非 `*at` 路径，`faccess` 退化 `access()` |
| `ttyname_r` 返回类型 | `PCHAR`（`s_api.h`） | `INT`（`s_api.h`） | `crates/libc` 以 64 位 `usize` 私有外部符号 + 运行时判别包装统一返回 POSIX `c_int` |
| `sem_t` 内部布局 | `SEM_pvPxSem` 偏移 0，`SEM_ulPad[5]` | `SEM_pvPxSem` 偏移 24，`SEM_ulPad[3]` | 总大小 56B、对齐 8B 一致；按不透明同步句柄处理 |
| `emutls_{key,mutex,size}` | `libvpmpdm.so` 未导出 | `libvpmpdm.so` 已导出 | 单二进制正常；3.6.5 上多 `cdylib` 各自静态链 `libgcc.a` 存在多 `emutls_key` 风险，带 `std` 的 `cdylib` 禁止 `dlclose` |
| 符号提供方迁移 | `kill`/`raise`/`sigqueue` 仅在 `symbol.c` | 同时存在于 `symbol.c` 与 `libvpmpdm.so` | `crates/libc` 64 位参数包装兼容两版本 |
| 仅 3.9.0 新增网络常量与辅助符号 | 缺失 | 新增 `IP_MTU_DISCOVER`、`SO_*FILTER`、`SO_TIMESTAMP*`、`getauxval`、`getline`/`getdelim` | 常量按 `ecs365` 作用域豁免；ARM64 硬件探测改用固定 `x0` 的 `mrs` |
| `pipe2` 非阻塞空读 | 3.9.1 LTS 返 `-1/EAGAIN` | 3.9.0 ECS 返 `0`（`errno=0`） | 明确记录为跨版本行为差异，上层处理管道非阻塞读须防备返回 `0` |
| 其他运行期行为分化 | 3.9.1 LTS 非 tty `tcgetattr` 返 `ENOSYS`；高并发 `clone_accept` 偶发 `ENOBUFS` | 非 tty `tcgetattr` 返 `ENOTTY`；ramfs 越界 `lseek` 修改文件长度 | 记录为已知差异并在双板回归探针中显式断言 |

说明：经双板实测，两基线的 `socket`/`socketpair`/`pipe2`/`eventfd` 均原生正确支持 `*_NONBLOCK`/`*_CLOEXEC` 标志，且 `accept`/`accept4` 均不继承监听 socket 的 `O_NONBLOCK`。

### 2.3 双基线共有的 SylixOS 内核限制

以下问题在 3.6.5 与 3.9.0 均存在，与双基线兼容策略无关：

- **`sys_realpath` 不展开符号链接**：两版本 `vpmpdm.c` 均直调 `sys_realpath()`（只做 `ioFullFileNameGet`），因此 `std::fs::canonicalize` 必须自实现。
- **`posix_spawn` 参数静默截断**：两版本均受 `LW_CFG_SHELL_MAX_PARAMNUM=128` 限制且超限静默截断，`sysconf(_SC_ARG_MAX)` 误报 `64`；`std` 前置返回 `E2BIG`，`argmax` 限制单批 `<= 120`。
- **`ptmalloc3` 8 字节对齐**：两版本 64 位 `MALLOC_ALIGNMENT=8`，`std` 必须设 `MIN_ALIGN=8` 使 `align >= 16` 走 `posix_memalign`。
- **缺失 POSIX 机制**：两版本均无 `fork()`、`pthread_atfork()`、`mkfifo()`、`futimens()`、`dup3()`、`dl_iterate_phdr()`、原生 `PT_TLS`、`SO_REUSEPORT`、`SO_PEERCRED`、`POLLRDHUP`/`EPOLLRDHUP`。
- **状态字与 I/O 语义差异**：`sys/wait.h` 中 `WIFSTOPPED`（`0xff0000`）与 `WIFEXITED`/`WIFSIGNALED`（`0xff00`）非互斥；`LW_VPROC_EXIT_FORCE` 与非主线程 `exit(code)` 会污染 `VP_iExitSignal` 形成 `0x09XX`/`0x0fXX`；`eventfd` 非阻塞空读置 `EAGAIN` 但返 `0`；`readv` 在阻塞 socket 上填满所有 `iovec` 易死锁；`AF_UNIX` 存在 `connect` 同步等待、`MSG_PEEK` 重复拷贝与 `SHUT_WR` 丢弃未读缓冲问题。
- **`VPROC_EXIT_FORCE=0` 进程退出**：默认不强杀未退出后台线程，程序须显式接管 `SIGTERM` 并关闭运行时（如 `tokio::runtime::Runtime::shutdown_timeout`）。

### 2.4 3.6.5 兼容与演进策略

- **当前默认策略**：保持 3.6.5/3.9.0 交集作为默认 ABI，确保同一份 `aarch64-unknown-sylixos` 二进制可直接部署于 LTS 与 ECS 存量板卡。
- **退场与解锁条件**：当不再需要兼容 3.6.5 LTS（或针对纯 3.9.0+ 产品线单独构建）时，可将基线切至 3.9.0+，一次性在 `libc`/`std`/`rustix`/`nix`/`faccess` 解锁 14 个 `*at` 函数、`AT_*` 宏、`getauxval` 与共享 `emutls_*`，并移除 `ttyname_r` 与 `sem_t` 的 3.6.5 兼容分支。

## 3. 目标、宿主机与分发支持矩阵

| 维度 | `aarch64-unknown-sylixos` | `x86_64-unknown-sylixos` |
|---|---|---|
| 验证级别 | 双板真机全量验证（RK3568J 3.9.1 LTS + RK3588 3.9.0 ECS） | 离线工具链、ABI 与 ELF 验证（无真机板卡，未板端实测） |
| 目标页对齐与关键 ABI 标志 | `max-page-size=0x10000`、`-fPIC`、`-ffixed-x18`、`-mstrict-align`、`-mno-outline-atomics`、`wchar_t=c_uint` | `max-page-size=0x1000`、`-fPIC`、`-m64`、`-mno-red-zone`、`-mlong-double-64`、`-fno-omit-frame-pointer`、`wchar_t=c_int` |
| Panic 与栈展开 | `PanicStrategy::Unwind`（`eh_frame_header: false`，复用 `crtbegin.o` + `libgcc.a`） | `PanicStrategy::Unwind`（`eh_frame_header: false`） |
| TLS 模型 | `TlsModel::Emulated`（`has_thread_local: true`，零 `PT_TLS`） | `TlsModel::Emulated`（`has_thread_local: true`，零 `PT_TLS`） |
| 生态边界 | 全部 25 个补丁 crate 与真实应用（`fd`/`xh`/`rg`/`rusqlite`/`redb`/`axum+rustls`）已验证 | `aws-lc-sys 0.48.0` 暂缺 `x86_64_unknown_sylixos` 预生成绑定，其余核心 crate 与 `ring` 已离线编通 |
| `#![no_std]` + `panic=abort` | 须配合 `RUSTC_BOOTSTRAP=1` 与 `-Z build-std=core,alloc`（复用内置离线 `rust-src`） | 同左 |

- **宿主机 ABI 基线**：`x86_64-unknown-linux-gnu`。已启用 `[llvm] static-libstdcpp = true` 彻底消除 `libstdc++.so.6` / `GLIBCXX_3.4.32` 依赖；当前 Debian 13 构建产物中 `librustc_driver` 因静态链入系统 `libstdc++.a` 引入 `__isoc23_strtoul@GLIBC_2.38` 与 `arc4random@GLIBC_2.36`，硬性门槛为 **`GLIBC_2.38`**（`rustc`/`rustdoc`/`sylixos-rust-ld`/宿主 `libstd` 均为 `GLIBC_2.34`，`pidfd_*@GLIBC_2.39` 为弱符号）。若对外发布需兼容 Ubuntu 22.04（glibc 2.35）或 Debian 12（glibc 2.36），须在对应老版本 glibc 容器中构建。
- **分发体量与可复现摘要**：经 `libLLVM.so.*` 相对软链去重与默认全量 strip（`rustc`/`rustdoc`/`cargo`/`sylixos-rust-ld`/`libLLVM`/`librustc_driver`/宿主 `libstd`），发布包 `sylixos-rust-toolchain-1.100.1-linux-x86_64.tar.gz` 由 `300.0 MiB`（`314,555,770 B`）缩至 **`222.27 MiB`**（`233,063,258 B`，**-25.9%**），解压由 `995.9 MiB` 缩至 **`715.87 MiB`**（**-28.1%**）。打包启用 `--sort=name --owner=0 --group=0 --numeric-owner`、统一 `SOURCE_DATE_EPOCH` mtime、`gzip -n -9` 与 `[rust] remap-debuginfo = true` + `--remap-path-prefix`，`dist/` 全量产物宿主个人路径 0 命中，随包输出 `MANIFEST.json` 与 `share/sylixos/patch-crates-io.toml`。
- **生态补丁治理与上游化顺序**：25 个补丁 crate 由 `crates/UPSTREAM.toml` 锁定上游版本与 SHA-256，最小补丁归档于 `patches/crates/`，经 `tools/crates-sync.py` 执行补丁导出、漂移检查、3-way rebase 与消费端 `.cargo/config.toml` 生成。上游化须遵循依赖顺序：`rustc` Tier-3 target -> `rust-lang/libc` -> `cc`/`errno`/`getrandom`/`socket2`/`mio`/`tokio` -> `nix`/`rustix`；`ring`/`aws-lc-sys` 长期以本地薄补丁维护。

## 4. 原语级微基准实测基线（`tests/microbench`）

基于 `tests/microbench --quick --json` 在双板与 Linux x86_64 宿主上的实测数据（测后 `/tmp` 与 `ps` 零残留）：

| 原语维度 | 指标 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) | Linux x86_64 宿主对照 | 关键结论 |
|---|---|---|---|---|---|
| **`poll` O(n) 扩展** | 16 / 128 / 512 / 1024 fds 空轮询均值 | `142.9 / 1167.0 / 4693.4 / 10062.7 µs` | `74.3 / 847.1 / 4868.6 / 10087.9 µs` | `0.26 / 2.35 / 8.86 µs`（至 512 fds） | 线性退化约 `8.9–9.9 µs/fd`，较 Linux 慢约 500x，1024 fds 单次超 10 ms |
| **`emutls` 读写** | `tls_read` / `tls_rw` vs `stack_cell` | `57.32 / 59.06 ns` vs `4.27 ns`（`13.4x`） | `48.07 / 28.90 ns` vs `1.84 ns`（`15.7–26.2x`） | `0.392 ns` vs `0.392 ns`（`1.0x`） | 模拟 TLS 单次访问较栈变量慢 13–26x |
| **`emutls` 线程析构** | 24 线程 bare vs `+8 Drop TLS` | `3788.8` vs `3823.1 µs`（`+34.3 µs`），192/192 | `2351.0` vs `2466.0 µs`（`+115.0 µs`），192/192 | 正常 | 析构 100% 触发，附加开销占线程周期 <5% |
| **`vutex` 常规同步** | 无竞争 `Mutex` / `Condvar` 半往返 | `22.5 ns` / `2.57 µs` | `21.8 ns` / `2.43 µs` | — | 2/4/8 线程竞争 `Mutex`：`144.9/157.7/134.6 ns`（LTS）、`90.0/116.2/101.7 ns`（ECS） |
| **`vutex` 惊群放大** | 2 / 4 / 8 等待者 `herd_amplification` | **`2.00x / 4.00x / 8.00x`**（post `1.98/2.70/4.10 µs`） | **`2.00x / 4.00x / 8.00x`**（post `1.59/2.16/3.76 µs`） | — | 因缺指定数量唤醒被迫 `WAKEALL`，实证全量惊群；首唤醒 `5.1–14.0 µs` |
| **`MIN_ALIGN=8` 开销** | `align(8)` vs `align(16)`（16–4096B） | `1522–1526` vs `1565–1571 ns`（`1.03x`） | `1840–1891` vs `1982–2033 ns`（`1.06–1.08x`） | ~6 ns | 主瓶颈是 `ptmalloc3` 单次 alloc+free 约 `1.5–1.9 µs`；`posix_memalign` 仅引入 3%–8% 额外开销 |

## 5. SylixOS Base 内核与 libc 根因改进清单

以下问题在工具链层只能规避、无法根治，按工程收益排序建议在 SylixOS Base 侧推进：

| 优先级 | 缺陷 | 现状影响 | Base 侧根治方向 |
|---|---|---|---|
| **P0** | 无真事件驱动多路复用 | `epoll`/`poll` 底层退化为 `pselect` + 2048 槽轮询，1024 fds 单次破 10 ms 且缺 `EPOLLET`/`POLLRDHUP` | 在内核实现 O(1) 就绪队列多路复用并补齐 `EPOLLET`/`POLLRDHUP` |
| **P0** | `ptmalloc3` 64 位 `MALLOC_ALIGNMENT=8` | `std` 强制 `MIN_ALIGN=8`，所有 16B 对齐分配退化为 `posix_memalign`（且分配器单次耗时 `1.5–1.9 µs`） | 在 64 位 `ptmalloc3_sylixos.h` 将 `MALLOC_ALIGNMENT` 调整为 `16U` 并优化分配路径 |
| **P0** | 无原生 ELF `PT_TLS` 重定位（且 3.6.5 未导出 `emutls_*`） | 模拟 TLS 访问慢 13–26x；多 `cdylib` 在 3.6.5 存在独立 `emutls_key` 隐患，带 `std` 动态库禁止 `dlclose` | ELF 加载器实现原生 `PT_TLS` 重定位；LTS 同步补导出 `emutls_{key,mutex,size}` |
| **P1** | 缺少 `dl_iterate_phdr` | `backtrace` 无法使用 `gimli` 解析 DWARF，仅靠 `dladdr` 输出符号名且文件行号恒为 `None` | 在动态加载器实现并导出标准 `dl_iterate_phdr` |
| **P1** | `vutex` 无指定唤醒数量参数 | 单唤醒 `futex_wake` 被迫带 `WAKEALL`，实测产生 N 倍全量惊群 | 扩展 `_VutexWakeQueue` 支持唤醒精确 `N` 个等待线程 |
| **P1** | `sys/wait.h` 非互斥与 `VP_iExitSignal` 污染 | `WIFSTOPPED` 与 `WIFEXITED` 重叠；多线程 `exit(1)` 与外部 `kill -9`/`-15` 不可区分 | 修正等待状态字位布局并隔离线程清理信号与进程退出码 |
| **P1** | `posix_spawn` 超 128 项静默截断与 `_SC_ARG_MAX=64` | 需在 `std` 与 `argmax` 双重防御，批处理性能与上限受限 | 超限时返回 `E2BIG` 并提高参数上限，修正 `sysconf(_SC_ARG_MAX)` |
| **P2** | `sys_realpath` 不展开符号链接 | `std::fs::canonicalize` 须用户态逐段 `lstat`+`readlink` 重写 | 在 `sys_realpath` 完整支持中间与末级符号链接展开及 `ELOOP` 检测 |
| **P2** | `af_unix` / `eventfd` / `pipe2` / `readv` / Newlib `libm.a` 偏差 | `MSG_PEEK` 重复拷贝、`SHUT_WR` 丢未读缓冲、`eventfd` 空读返 `0`、3.9.0 `pipe2` 空读返 `0`、`readv` 阻塞死锁、`tgamma` 域错误与 `errno` 污染 | 按 POSIX 修复对应内核驱动与 `ioInterface.c`，升级或修补 `libm.a` |
