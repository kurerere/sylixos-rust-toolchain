# 上游官方测试套件双板实测归档

本文档记录 `aarch64-unknown-sylixos` 工具链在 5 大上游测试套（共 200 个 ELF 测试二进制）上的双板实测基线、本轮根因修复与 FAIL -> PASS 回归结果、按三类归因整理的预期失败清单，以及第 3 阶段生态补丁与真实 CLI 应用（`fd`、`xh`）的双板端到端验收记录。

## 验证环境与基线约束

- 目标开发板：
  - **RK3568J（SylixOS 3.9.1 LTS）**：4 核 ARM64，对应 `ecs365` 符号基线。
  - **RK3588（SylixOS 3.9.0 ECS）**：8 核 ARM64，对应 `ecs390` 符号基线。
- 静态与离线校验：
  - 全部 200 个第 1~2 阶段测试 ELF（启用 `-Zpanic_abort_tests`）及第 3 阶段生态测试与应用 ELF 均通过 `tools/check-elf.py` 双基线交集符号检查（`libvpmpdm.so` + `libcextern.so`，8,647 符号）；升级后的 `tools/check-elf.py` 进一步启用 `readelf -W --dyn-syms`（过滤 `HIDDEN`/`INTERNAL`）、`cdylib` 与 `libvpmpdm.so` 提供方隔离、`DT_NEEDED` 白名单、`--sysroot`/`--extra-lib`（支持 `-C prefer-dynamic`）、`DT_RPATH`/`RUNPATH`、`PT_INTERP`、可执行 `PT_GNU_STACK`、ARM64 内联 LSE 指令拦截与 `--strict-release` 宿主路径检查。
  - `crates/libc` 通过 `tools/abi-probe/run.py` 四维全量离线校验：第 1~2 阶段覆盖 1,349/1,349 公开 API，第 3 阶段增补后升级至 1,539/1,539，补齐 `WIFCONTINUED` 并收敛 wait 宏后升级至 **1,540/1,540（100.0%）**；全部豁免均显式限定基线作用域，`SA_ONESHOT`/`SA_RESETHAND` 纳入低 32 位 rodata 数值校验，启用 `FUNC`/`OBJECT` 类型与提供方校验，双基线布局、签名、动态符号错误均为 0。
- 板端执行约定：使用 `tools/sylixos-test-runner.py` 配合 `--test-threads=1` 在目标默认 `VPROC_EXIT_FORCE=0` 下串行运行；`ring` 缺失的 58 份上游 0.17.14 `.txt` 测试向量与 `parking_lot 0.12.5` 测试源码通过外部缓存叠加构建，不污染仓库。
- `ring` ARM64 硬件密码特征实测：双板执行 `mrs id_aa64isar0_el1` 均返回 `0x0000100010211120`、零 `SIGILL`，硬件 AES/PMULL/SHA2 指令启用（AES-128-GCM 925 / 941 MiB/s，SHA-256 761 / 780 MiB/s）。

## 五大上游测试套双板统计

下表记录首轮全量基线实测结果（各测试二进制均以最终 `test result:` 行为准）；6 项工具链与运行器缺陷修复后的精准回归结果见下一节：

| 测试套 | ELF 数 | RK3568J (3.9.1 LTS) 基线 | RK3588 (3.9.0 ECS) 基线 | 说明 |
|---|---:|---|---|---|
| `coretests` + `alloctests` | 5 | 回归验证（见下节） | 2/5 PASS，4,412P / 138F / 55I | `coretests` 2,766P/24F/5I；`alloctests` 1,646P/114F/48I；其余 3 个二进制含 2 个 `*_alloc_error`（全 PASS）及 2 项 ignored（共 55I） |
| `rust/library/std`（集成 24） | 24 | 22/24 PASS，422P / 15F / 34I | 22/24 PASS，417P / 20F / 34I | 3.9.0 多出 5 项 `sync::oneshot` `MIN_ALIGN=16` 失败（已修） |
| `rust/library/std`（单元 `dylib:std`） | 1 | 374P / 35F / 16I | 377P / 32F / 16I | 425 用例全覆；3.9.0 8 核额外通过 2 项大目录/并发 mkdir 与 `clone_accept_concurrent` |
| `crates/ring`（含 58 `.txt` 向量） | 15 | 15/15 PASS，174P / 0F / 0I | 15/15 PASS，174P / 0F / 0I | 双板全绿，零失败 |
| `parking_lot`（含 6 维压测） | 5 | 4/5 PASS，100P / 9F / 0I | 4/5 PASS，100P / 9F / 0I | `parking_lot_core` 12/12、`parking_lot_stress` 6/6、`issue_{203,392}` 全绿；9F 全为 `panic=abort` |
| `crates/tokio` Tier-1 | 91 | 87/91 PASS，1,051P / 5F / 7I | 88/91 PASS，1,051P / 5F / 7I | 含 `lib:tokio` 与 sync/time/io/macros/rt/task（共 1,063 用例） |
| `crates/tokio` Tier-2 | 39 | 34/39 PASS，138P / 7F / 0I | 27/39 PASS，131P / 14F / 0I | 3.9.0 7 个 `signal_*` 命中 `MIN_ALIGN=16`（已修）；其余 7F 双板一致 |
| `crates/tokio` Tier-3 | 20 | 6/20 PASS，266P / 30F / 1I | 7/20 PASS，266P / 30F / 1I | 含 UDS 6、process 10、`rt_common` 139 用例（双板均 133P/6F） |
| **修前基线合计** | **195 / 200** | **168/195 PASS，2,525P / 101F / 58I** | **165/200 PASS，6,928P / 248F / 113I** | `tokio` 150 ELF 共 1,505 用例：3.9.1 基线 127/150 (1,455P/42F/8I)，3.9.0 基线 122/150 (1,448P/49F/8I) |
| **修后回归合计** | **195 / 200** | **170/195 PASS，2,529P / 97F / 58I** | **175/200 PASS，6,980P / 196F / 113I** | 3.9.0 净转绿 52 项（10 ELF 转 PASS：46 项 `MIN_ALIGN=16` + 3 项 `gamma` + 1 项 `mio` + 2 项退出状态字）；3.9.1 净转绿 4 项（全部在 `tokio`，对应 `tokio` 127/150→129/150、1,455P/42F→1,459P/38F）；3.9.0 `tokio` 122/150→131/150（1,448P/49F→1,461P/36F，净转绿 13 项） |

## 本轮根因修复与 FAIL -> PASS 回归验证

### 6 项根因修复

1. **`crates/libc` ABI 与符号补齐**：修正 `nl_item` 为 `c_long`；为 `kill`/`sigqueue`/`fgets` 补齐 64 位 ABI 内部包装；补充 `pthread_atfork` 声明；`ttyname_r` 首轮曾对 `ecs365` 暂设签名豁免，随后已改为 64 位私有 `#[link_name = "ttyname_r"]` 包装函数统一桥接 `ecs365`（返回 `PCHAR`）与 `ecs390`（返回 `INT`）。
2. **内存最小对齐（`rust/library/std/src/sys/alloc/mod.rs`）**：SylixOS 应用堆 `ptmalloc3` 硬编码 `MALLOC_ALIGNMENT = 8`，原 `aarch64` 分支 `MIN_ALIGN = 16` 导致 16B 对齐请求（`u128`、`BTreeMap` 节点、`signal-hook-registry` 等）走 `malloc` 触发未对齐 UB（3.9.0 基线累计命中 46 例失败）。将 `target_os = "sylixos"` 归入 `MIN_ALIGN = 8` 后，所有 `align >= 16` 请求统一走 `posix_memalign` 与 `realloc_fallback`。
3. **伽马函数域错误与 `errno` 保护（`rust/library/std/src/sys/cmath.rs`）**：SylixOS GCC 静态 Newlib `libm.a` 的 `e_tgamma.o`/`ef_tgamma.o` 未对负整数与 `-inf` 返 `NaN`，且 `wf_tgamma.o` 对有限输入误写 `errno = ERANGE`。在 `std/src/sys/cmath.rs` 为 `sylixos` 包装 `tgamma`/`tgammaf`（拦截 `-inf` 与负整数返 `NaN`，保留 `±0.0 -> ±inf`，`tgammaf` 经 `tgamma(n as f64) as f32` 计算）。
4. **退出状态字信号污染还原（`rust/library/std/src/sys/process/unix/sylixos.rs`）**：SylixOS `LW_VPROC_EXIT_FORCE` 清理子线程产生 `0x09XX`，非主线程调 `exit(code)` 经 `sigqueue(..., SIGTERM, code)` 产生 `0x0fXX`，而真实外部 `kill -KILL`/`kill -TERM` 低字节恒为 `0x01`（`0x0901`/`0x0f01`）。扩展 `ExitStatus` 还原 `0x0900`/`0x0902..=0x09ff` 与 `0x0f00`/`0x0f02..=0x0fff`，保留 `0x0901`/`0x0f01` 真实信号语义；板端 `0x0fXX` 状态字还原原由 `tools/sylixos-test-runner.py` 兜底，commit `100fd39` 后已迁由 `sydb` 原生接管。
5. **`mio` poll 批量上限与防饥饿（`crates/mio/src/sys/unix/selector/poll.rs`）**：删除无视调用方容量的 `events.reserve(num_fd_events)`，前置 `max_events == 0` 早返回，引入 `next_poll_idx` 对连续 `poll_fds` 做环形轮转扫描，并保持未输出就绪 fd 的关注掩码与延迟关闭状态以保证下次 `poll` 可见。
6. **板端测试执行器稳定性加固（`tools/sylixos-test-runner.py`）**：失败二分阶段若用户未指定 `--test-threads` 自动追加 `--test-threads=1`，避免多线程并发 `abort()` 触发不可杀 `STAT=SEM, SAFE=YES` 残留；超时强杀后的活跃映射检测与防误删保护原由 `tools/sylixos-test-runner.py` 兜底，防止 ramfs 复用 `st_ino` 命中 `LW_LD_VMSAFE_SHARE` 污染后续上传的二进制，commit `100fd39` 后已迁由 `sydb` 原生接管。

### 双板 FAIL -> PASS 回归与边界探针结果

以下 16 个修复后独立编译的 ELF 均通过双基线 `tools/check-elf.py` 并在双板全部通过（下表记录各回归二进制/子集复测通过的全量用例数，包含原基线在单板已通过的对照用例；两板相对首轮基线的净转绿增量为 3.9.0 52 项、3.9.1 4 项）：

| 回归项 | 对应修复 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) |
|---|---|---|---|
| `fix-boundary-probe`（对齐矩阵 / `gamma`+`errno` / `mio` 轮转 / `ExitStatus` 边界） | 修复 2/3/4/5 | PASS（4/4） | PASS（4/4） |
| `lib:alloctests` `test_iter_mut_mutation` | 修复 2 | 1/1 PASS | 1/1 PASS |
| `test:alloctests` `correct_u128_*` + `overaligned` | 修复 2 | 16/16 + 3/3 PASS | 16/16 + 3/3 PASS |
| `test:coretests` `num::cast::test_bounded_cast_*` | 修复 2 | 144/144 PASS（含原 14F） | 144/144 PASS（含原 14F） |
| `test:coretests` `num::floats::gamma::test_{f16,f32,f64}` | 修复 3 | 3/3 PASS | 3/3 PASS |
| `std` `test:sync` 5 项 `oneshot::*` | 修复 2 | 5/5 PASS | 5/5 PASS |
| `lib:tokio` `busy_turn_takes_busy_batch` + `does_not_register_signal_if_queue_empty` | 修复 5 + 2 | 2/2 PASS | 2/2 PASS |
| `tokio` `test:process_stdin_shutdown` | 修复 4 + 2 | 4/4 PASS | 4/4 PASS |
| `tokio` 7 个 `signal_*` ELF | 修复 2 | 7/7 PASS | 7/7 PASS |
| `tokio` `test:rt_local`（含 `test_spawn_local_panic` `0x0f32`） | 修复 4（`sydb`） | 9/9 PASS（`client`/`cli`/`log_stream`） | 9/9 PASS |

专项边界探针 `fix-boundary-probe` 覆盖明细：
- 对齐矩阵：`align ∈ {1,2,4,8,16,32,64,4096,131072}` × `size ∈ {1,7,16,64,4096,163840}` 在主 arena 与 6 并发子线程非主 arena 下执行 `alloc`/`alloc_zeroed`/`realloc`（含跨 128 KiB mmap 阈值扩缩容）/`dealloc`，逐次校验对齐与字节保真。
- 伽马函数：`f16`/`f32`/`f64` 全特殊值（`±0.0`/`-1.0`/`-2.0`/`-inf`/`+inf`/`NaN`/常规点）精确匹配，且有限输入前后 `errno` 严格为 `0`。
- `mio` 轮转：`Events::with_capacity(0)` 早返回不消费；`Events::with_capacity(2)` 对 5 个就绪 `UnixStream` 严格返回 `[2,2,1]` 且不扩容；5 轮 `reregister` 压测 5 个 Token 各精确服务 2 次。
- `ExitStatus` 位模式：`0x0000`/`0x002a`/`0x0900`/`0x0932`/`0x0901`/`0x0f00`/`0x0f32`/`0x0f65`/`0x0f01`/`0x0601` 全部 10 组边界精确匹配。

## 预期失败三类归因清单（修复后剩余项）

上述 6 项修复合入后，5 大上游测试套无遗留工具链或补丁功能缺陷。剩余预期失败分为以下三类：

### 一、SylixOS 内核 / 协议栈 / VFS 差异

| 模块与用例 | 现象 | 内核根因与源码定位 |
|---|---|---|
| `std::fs::tests::set_get_unix_permissions` | `chmod(dir, 0)` 后 `stat` 仍返回 `0o400` | `/tmp` ramfs 对目录保留最低读权限位 |
| `std::fs::tests::test_fs_set_times_nofollow` | 返回 `ErrorKind::Unsupported` | SylixOS 仅提供 `utimes`（`system/ioLib/ioDir.c:494`），无 `utimensat`/`lutimes`；`std/src/sys/fs/unix.rs:2295` 正确返 `Unsupported`，上游测试白名单未列 `sylixos` |
| `std::fs::tests::test_rename_symlink` | 重命名悬空符号链接返 `ENOENT` | SylixOS VFS `rename` 解引用末级符号链接 |
| `std::os::unix::fs::tests::test_mkfifo` | 返回 `ENOSYS (71)` | 内核/ramfs 未实现 POSIX named FIFO |
| `std::net::{tcp,udp}::tests::bind_error` | `bind("1.1.1.1:9999")` 返回 `Ok` | SylixOS lwIP 允许绑定非本机地址，不返 `EADDRNOTAVAIL` |
| `std::net::tcp::tests::connect_error` | 连接 `0.0.0.0:1` 返 `ECONNRESET (54)` | lwIP 返回 `ConnectionReset`，不在测试预期集合中 |
| `std::net::tcp::tests::clone_accept_concurrent` | 3.9.1 LTS 返 `ENOBUFS (55)`（3.9.0 通过） | lwIP 对同一监听 socket 双线程并发 `accept` 的缓冲/邮箱限制 |
| `std::os::unix::net::tests::{timeouts,test_read_timeout,test_read_with_timeout,test_unix_stream_timeout_zero_duration}`、`tokio::tcp_accept_ready::unix_accepted_stream_reads_without_an_event` | 单线程先 `connect` 后 `accept` 阻塞超时 | SylixOS `AF_UNIX SOCK_STREAM` `connect()` 同步等待 `accept()` 握手（同 Cygwin）；另 `net/lwip/unix/af_unix.c:1784` 超时返 `0` 而非 `-1` |
| `std::os::unix::net::tests::test_unix_stream_peek` | 写入 4 字节后 `peek(&mut [0; 10])` 返回 `10` | 内核 `net/lwip/unix/af_unix.c:1742` 在 `MSG_PEEK` 未出队情况下仍因 `UNIQ_pmonoHeader != NULL` 跳转 `__recv_more` 重复拷贝至填满缓冲区 |
| `std::os::unix::net::tests::vectored` | `read_vectored` 首段读 6 字节返回 `6`（测试断言 `12`） | SylixOS `system/ioLib/ioInterface.c:1010` `readv` 循环强制填满所有 `iovec` 导致阻塞 socket 死锁，故 `std/src/sys/fd/unix.rs:144` 正确回退 `default_read_vectored` |
| `tokio::tcp_socket::{reuseport,send_buffer_size}` | `ENOPROTOOPT (42)` / 固定 `131070` | lwIP 不支持 `SO_REUSEPORT`，且 `SO_SNDBUF` 不可缩小于固定缓冲配置 |
| `tokio::udp::send_to_recv_closed_returns_err` | `recv` 5s 超时未收到错误 | lwIP 不向 connected UDP socket 传递 ICMP Port Unreachable |
| `tokio::tcp_stream::{try_read_buf,try_read_write}`、`tokio::uds_stream::{try_read_buf,try_read_write,poll_write_ready}` | `is_read_closed()` 循环等待超时 | SylixOS 无 `POLLRDHUP`/`EPOLLRDHUP`，对端半关闭不触发 `is_read_closed()`；`af_unix` 非阻塞写满行为存在差异 |
| `tokio::uds_cred`（2 项） | `SO_PEERCRED is not available` | 内核未提供 Linux `SO_PEERCRED` 选项 |
| `tokio::uds_split::split` | 读端收到空切片 `[]` 而非 `b"B"` | 内核 `net/lwip/unix/af_unix.c:780,1706` 收到对端 `SHUT_WR` 后置位 `SHUTD_R` 且在读取前直接返 EOF，丢弃队列中未读字节 |
| `tokio::uds_stream::epollhup` | 返回 `ENOTCONN`（测试预期 `ConnectionRefused`/`ConnectionReset`） | `af_unix` 监听关闭后返回错误码差异 |
| `tokio::uds_datagram::{try_send_recv,try_recv_buf}_never_block` | 队列满时 `try_send` 返回 `Ok(0)` 而非 `WouldBlock` | `af_unix` 非阻塞 `SOCK_DGRAM` 写满返回值差异 |
| `tokio::fs_try_exists::try_exists` | 目录 `0o244` 下仍可 `stat` | 板端以 UID 0 运行，root 权限模型同 FreeBSD root |
| `std::test:thread::sleep_very_long`、`tokio::rt_unstable_eager_driver_handoff::deadlocks_consistently`、`tokio::rt_common::*::shutdown_timeout{,_0}`（6 项） | 单测已输出 `ok`，进程退出时阻塞超时 | `VPROC_EXIT_FORCE=0` 下主线程等待遗留阻塞后台线程不强杀 |

### 二、历史 `panic=abort` 目标测试假设（已于 Wave 2A 切换默认 `panic=unwind` 后解除）

首轮基线测试阶段目标采用 `panic=abort`，依赖 `catch_unwind` 或子线程 `panic!().join().is_err()` 不终止进程的用例触发 `SIGABRT`。Wave 2A 切换默认 `panic=unwind` 后，下述类别已通过双板实测转绿（明细见文末 Wave 2A 表格，首轮 200 ELF 总表未整体重跑）：

- `alloctests`（`sort::tests::*`）：首轮归因粗计为 96 项（64 + 32），Wave 2A `panic=unwind` 精准筛选复测共 **112 项**（`panic_observable_is_less` 16 + `violate_ord_retain_orig_set` 48 + `panic_retain_orig_set` 48）全部转绿。
- `std` `test:sync`（14 项）：`lazy_lock_deref_mut_panic`、12 项 `mpmc`/`mpsc`/`mpsc_sync` `oneshot_*`（Wave 2A 均已转绿）与 `rwlock::test_rwlock_max_readers`（因上游测试未将 `sylixos` 列入 `(1<<30)-2` 上限而超时）。
- `std` `dylib:std`（1 项）：`io::stdio::tests::panic_doesnt_poison`（Wave 2A 已转绿）。
- `parking_lot`（9 项）：`{fair_mutex,mutex,rwlock}::tests::test_*_arc_access_in_unwind`、`once::tests::{poison_bad,wait_for_force_to_finish}`、`rwlock::tests::test_rw_arc_no_poison_{rr,rw,wr,ww}`（Wave 2A 全量 89 项已转绿）。

### 三、Linux 宿主机环境、上游测试白名单与高负载超时假设

- **板端无 `/bin/sh` 及 GNU coreutils（`echo`/`cat`/`sleep`/`true`）**：`std::process::tests::*`（13 项）、`lib:tokio::process::imp::orphan_on_error_tests::build_child_closes_remaining_pipes_when_stdio_registration_fails`（1 项）、`tokio` `process_{smoke,kill_after_wait,issue_8042,arg0,change_of_runtime,issue_42}`（9 项）。不依赖外部 shell 的进程测试（`std` `pipe-subprocess`、`process_spawning`、`tokio` `process_stdin_shutdown`、`process_kill_on_drop`）均通过。
- **依赖源码工作目录 `Cargo.toml`**：`tokio::rt_handle_block_on::*::basic_fs`（3 项，板端运行于 `/tmp` 临时目录）。
- **硬编码 Linux `waitpid` 位布局**：`std::sys::process::unix::common::tests::unix_exit_statuses`（1 项，构造 `exit_code << 8`，而 SylixOS `sys/wait.h` 为 `(sig << 8) | code`，`0x0100` 为 `SIGHUP`）。
- **上游测试 `cfg_attr` 白名单遗漏**：`std::fs::tests::file_lock_{blocking,double,drop,multiple_shared}`（4 项；SylixOS `flock` 实际成功未 panic，反被上游默认 `#[should_panic]` 判为失败；另 `file_lock_dup` 因内核 `dup` 关原 fd 释放 `flock` 触发断言而恰好满足 `should_panic`）。
- **debug 模式高负载耗时超过单步默认超时**：
  - RK3588（3.9.0 ECS）：`coretests` 7 项（`slice::select_nth_unstable` 与 6 项 `slice::split_off_*max_range*` 超 45s）、`alloctests` 1 项（`vec::test_drain_max_vec_size` 超 45s）。
  - RK3568J（3.9.1 LTS，4 核）：`std::fs::tests::{read_large_dir,concurrent_recursive_mkdir}`（2 项，3.9.0 8 核通过；`read_large_dir` 建 32,768 文件撞 ramfs 链表判重）、`tokio::io_read_to_end::read_to_end_doesnt_grow_with_capacity`（1 项，3.9.0 8 核通过）、`tokio::rt_threaded::many_multishot_futures`（1 项，50 万异步任务级联，3.9.0 8 核通过）。

## 第 3 阶段：生态补丁与真实 CLI 应用双板验收

本阶段在不改动上游只读 SylixOS Base 且严守双基线交集的前提下，新增 9 个生态补丁 crate（`rustix` 1.1.7、`nix-0.30/0.31/0.32`、`argmax` 0.4.0、`faccess` 0.2.4、`network-interface` 1.1.4、`openssl-probe` 0.2.2、`rand-0.8` 0.8.8），同步扩充 `crates/libc` 与离线 `rust-src` 打包，并完成全部补丁单测、此前被阻塞的上游集成测试，以及 `fd 10.5.2` 与 `xh 0.25.3` 双板真机端到端验收。

### 离线 ABI 与构建校验升级

- `crates/libc` 双基线增量：净增 25 个双基线均导出的函数（另含 4 个 `siginfo_t` 固有方法）、6 个结构体/类型（4 struct + 2 type）与 159 个常量（含 124 个实有 `_SC_*` 与 termios/socket/signal 常量，合计净增 190 项，零 `*at`/`AT_*` 符号），`tools/abi-probe/run.py` 全量校验由 1,349/1,349 升至 **1,539/1,539（100.0%）**，双基线均 `layout_err=0, sig_err=0, dyn_err=0`（`ecs365`：`rodata=3923, fns=445, syms=8669`；`ecs390`：`rodata=3952, fns=446, syms=9215`），零新增豁免。
- `tools/build-toolchain.sh` 离线 `rust-src`：完整打包 `library/`、重写路径后的 `libc/` 与 30 包离线 `vendor/`，支持 `cargo metadata --offline` 解析与 `--rust-src-only --tarball` 幂等刷新。

### 生态补丁与解锁的上游测试套双板结果

下表记录各生态库探针、单元测试及解锁上游集成测试的双板最终结果（全数通过双基线 `tools/check-elf.py`）：

| 测试对象 | ELF 数 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) | 结果说明与根因归档 |
|---|---:|---|---|---|
| `rustix 1.1.7` `rustix-check`（8 组运行时探针） | 1 | PASS (`rc=0`) | PASS (`rc=0`) | 覆盖 `process`/`param`/`system`/`time`/`getrandom`/`pipe+dup`/`eventfd+poll`/`mmap_anonymous`/`net` v4+unix+`sendmsg`/`recvmsg`/`fs`+`tempfile` |
| `rustix 1.1.7` `--lib --features all-apis` | 1 | 21P / 4F / 0I | 21P / 4F / 0I | 另 2 项 `#[should_panic]` 未开 `-Zpanic_abort_tests` 跳过；21 项 ABI 布局/常量断言全绿；4F 均为 `src/buffer.rs` 打开宿主机源码路径 `NotFound`（第 3 类） |
| `tempfile 3.27.0`（零改上游源码） | 6 | 4/6 ELF PASS，60P / 3F / 0I | 3/6 ELF PASS，59P / 4F / 0I | `env` 1/1、`tempfile` 2/2、`lib` 0/0 双板全绿；`spooled` 3.9.1 18/18、3.9.0 17P/1F；`namedtempfile` 31P/1F；`tempdir` 8P/2F（归因见下） |
| `nix 0.32.0` `nix-probe`（综合运行时探针） | 1 | PASS (`rc=0`) | PASS (`rc=0`) | 覆盖 `errno`/`sysconf`/`gethostname`/`User`/`stat`/`statvfs`/`Dir`/`pipe`/`fcntl`/`poll`/`socketpair`/`SockaddrIn`/`UnixAddr`/`ifaddrs`/`clock_gettime`/`getrlimit`/`sigaction` |
| `nix 0.32.0` `--lib --all-features` | 1 | **14/14 PASS** | **14/14 PASS** | 首轮捕获 `SockaddrLike::len()` 未读 `sa_len`（`from_sockaddr_un_named` 报 `128 vs 106`，13P/1F），三版本同步修复后全绿 |
| `tokio` `io_async_fd`（此前因缺 `nix` 阻塞） | 1 | 14P / 10F / 0I | 14P / 10F / 0I | 4 项 `register_error`/`try_new` 因 `mio` `poll` 延迟校验 fd，6 项因 `poll` 水平触发模拟与无 `POLLRDHUP` 差异（第 1 类） |
| `tokio` `net_unix_pipe`（此前因缺 `nix` 阻塞） | 1 | 8P / 9F / 0I | 8P / 9F / 0I | 另 2 项 `#[should_panic]` 未开 `-Zpanic_abort_tests` 跳过；8 项匿名管道核心用例全绿；8F 因内核 `mkfifo` 返 `ENOSYS (71)`（第 1 类），1F `anon_pipe_spawn_echo` 因板端无独立 `echo` ELF（第 3 类） |
| `argmax 0.4.0` `--lib` 单元测试 | 1 | **3/3 PASS** | **3/3 PASS** | 首轮捕获 ARM64 64 KiB 页减零 bug（原 4 项单测 1P/3F），改为 64 KiB 净字节预算并限制单批 `<= 120` 参数、精简合并单测为 3 项后双板 3/3 全绿 |
| `small-crates-probe`（4 个小补丁综合探针） | 1 | PASS (`rc=0`) | PASS (`rc=0`) | `faccess` 权限准确；`network-interface` 枚举 `lo0`/`en*`/`vn*` 与 MAC/IPv4/IPv6；`openssl-probe`+`rustls-native-certs` 零环境变量加载 138 / 137 张系统 CA；`rand-0.8`+`digest_auth` 零 panic 生成 291B 摘要头 |

`tempfile 3.27.0` 失败项归因（零工具链/补丁缺陷）：
- `namedtempfile::test_temp_path_resolve_missing_cwd`（双板）：删除当前目录后 SylixOS `getcwd()` 仍返回缓存路径而不返 `ENOENT`（第 1 类内核差异）。
- `spooled::test_seek_file`（仅 3.9.0 ECS，3.9.1 LTS PASS）：3.9.0 ramfs 对 26 字节文件越界 `lseek(SEEK_SET, 27)` 修改了文件长度，使后续 `lseek(SEEK_END, 0)` 返回 `27` 而非 `26`（第 1 类 3.9.0 ramfs 差异）。
- `tempdir::{dont_double_panic,test_rm_tempdir_threading}`（双板）：子线程显式 `panic!` 依赖 unwind（第 2 类 `panic=abort` 假设）。

### 真实 CLI 应用双板端到端验收

两款应用均以双基线兼容 Release ELF 部署于双板，并在默认 `VPROC_EXIT_FORCE=0` 下完成全项功能、并发压测与清理检查（测后双板均无残留进程、内存/线程泄漏或临时目录残留）：

#### 1. `fd 10.5.2`（release `2.8 MiB`，双板各 18/18 功能项 + 5/5 并发压测 ALL PASS）

| 验收维度 | 用例覆盖 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) |
|---|---|---:|---:|
| 基础检索与过滤 | `--version`、正则、`-g`、`-e`、`-t f/d`、`-d 1`、`-H`、`.gitignore`+`-I`、`-S +4k`、`-0`、`--color=always`（验证 `ctrlc` 线程在 `VPROC_EXIT_FORCE=0` 下 0.02~0.06s 退出无阻塞） | 12/12 PASS | 12/12 PASS |
| 单文件并发执行 `-x` | 150 唯一内容文件 `-x wc -c` 与 `-x sha256sum`（3.9.1 LTS `-j 4`、3.9.0 ECS `-j 8`，输出逐条精确核对） | 2/2 PASS | 2/2 PASS |
| 批处理自动拆批 `-X` | 150 文件（自动拆为 **2 批** `total`，150/150 命中）与 260 文件（自动拆为 **3 批** `total`，260/260 命中）分别执行 `-X wc -c` / `-X sha256sum`，跨过 `LW_CFG_SHELL_MAX_PARAMNUM=128` 零 `E2BIG`、零静默截断 | 4/4 PASS | 4/4 PASS |
| 连续 5 轮并发压测 | 连续 5 轮 150 文件 `-x sha256sum`（每板 750 次、双板共 **1,500 次并发 `posix_spawn`**），压测前后 `ps`、物理内存、内核内存与线程数无泄漏 | 5/5 PASS | 5/5 PASS |

#### 2. `xh 0.25.3`（release `17 MiB`，双板各 19/19、合计 38/38 ALL PASS）

| 验收维度 | 用例覆盖 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) |
|---|---|---:|---:|
| 本地确定性 HTTP/1.1 | `GET`+Query+Header、`POST` JSON、`POST` stdin、`PUT`、`DELETE`、`/gzip` 解压、`/redirect/3 --follow`、multipart 上传 SHA-256、1 MiB `--download` SHA-256 | 9/9 PASS | 9/9 PASS |
| 本地 HTTPS (TLS 1.3 + `h2`) | `--verify=<ca.pem> --http-version=2`、`SSL_CERT_FILE=<ca.pem>` 走 `rustls-native-certs`、无 CA 校验按预期拒连（`rc=1`） | 3/3 PASS | 3/3 PASS |
| 认证与网卡绑定 | `--auth-type=basic`、`--auth-type=digest`（RFC 2617 MD5 `qop="auth"` 验证 `rand-0.8` 零 panic）、`--interface <ifname>`（验证 `network-interface` 绑定） | 3/3 PASS | 3/3 PASS |
| 公网 HTTPS 与纯 `native-roots` | `https://example.com`（`HTTP/2.0 200 OK`）、`https://www.baidu.com`（`HTTP/1.1 200 OK`），以及显式排除 `webpki-roots` 的 `native-roots-probe`（`reqwest 0.12.28` 仅启 `rustls-tls-native-roots,http2`）在默认环境与进程内清空 `SSL_CERT_FILE`/`SSL_CERT_DIR` 两种场景均返 `HTTP/2.0 200 OK` | 4/4 PASS | 4/4 PASS |

## 审查修复与 `aws-lc-sys` RK3588（SylixOS 3.9.0 ECS）回归验收

本轮完成双基线 `ttyname_r` 包装、`std`/`rustix`/`nix`/`socket2`/`cc`/`aws-lc-sys` 根因修复、`unexpected_cfgs` 宿主机 `check-cfg` 补齐（含 `getrandom-0.3`/`0.4`）与工具脚本增强后，在 RK3588（SylixOS 3.9.0 ECS，`VPROC_EXIT_FORCE=0`）上完成离线校验与板端实测回归。

### 离线校验结果

| 校验项 | 结果 | 关键指标 |
|---|---|---|
| `tools/abi-probe/run.py` | PASS | `ecs365`：`rodata=3923 layout_err=0 sig_err=0 (fns=445, shims=3, statics=2) dyn_err=0 (syms=8669) audited=1539/1539 (100.0%, auto=97.4%)`；`ecs390`：`rodata=3952 layout_err=0 sig_err=0 (fns=445, shims=3, statics=2) dyn_err=0 (syms=9215) audited=1539/1539 (100.0%, auto=97.79%)` |
| `tools/check-repo.py --require-dist` | PASS | 全部引用 `target_os = "sylixos"` 的补丁 crate 宿主机检查 0 错 0 `unexpected_cfgs` 警告，`patches/` 与 `dist/`（`libc`/`std`/`aarch64-sylixos-rust-ld`）同步一致 |
| `SYLIXOS_CC` 独立工具链探针（`cc-probe`） | PASS | 移除 PATH 中的官方工具链目录并通过符号链接设置 `SYLIXOS_CC`，`-Werror -Wconversion` 下编译 `<stdatomic.h>` + `<regex.h>`（耗时 1.87s）；双基线 `check-elf.py` PASS（`needed=['libvpmpdm.so', 'libcextern.so']`，`baseline_syms=8647`，0 `PT_TLS`，0 outline atomics） |
| `aws-lc-sys`（`cc_builder`） | PASS | 双基线 `check-elf.py` PASS（`needed=['libvpmpdm.so', 'libcextern.so']`，`baseline_syms=8647`，0 `PT_TLS`，0 outline atomics）；`AWS_LC_SYS_CMAKE_BUILDER=1` 因宿主机 `PATH` 未安装 `cmake` 跳过 |

### RK3588（SylixOS 3.9.0 ECS）板端实测

| 测试项 | 结果 | 覆盖内容 |
|---|---|---|
| `verify-probe`（10 组探针 + `--exec-test`） | PASS | `aws-lc-sys`：`CRYPTO_library_init()`、`RAND_bytes`、SHA-256（`""`/`"abc"`）、AES-256-GCM 加解密往返、4 线程 × 64 次并发 `RAND_bytes` + SHA-256；`libc::ttyname_r`：空指针/零长度返 `EINVAL (22)`、非法 fd/pipe/`/dev/null` 返 `ENOTTY (25)` 及 `ecs365`/`ecs390` 返回解码单测；`WaitStatus`（`nix-0.32`/`rustix`）：`0x110000` -> `Stopped(SIGSTOP)`（`exited()==false`）、`0x002a` -> `Exited(42)`、`0x0901` -> `Signaled(SIGKILL)`；`Command::spawn`：129 argv/129 envp 返 `E2BIG`、120 argv 执行 `/usr/local/bin/wc /dev/null ...` 退出码 0；`Command::exec`（含 30s 休眠后台线程，`VPROC_EXIT_FORCE=0`）干净退出（`0 0 0 /dev/null`）；`canonicalize`：`chdir` 进入符号链接目录后相对路径正确展开为真实路径；`std::os::unix::net` 握手与 `local_addr`；`socket2` `accept()`/`accept4(0)` 清除继承 `O_NONBLOCK`、`accept4(SOCK_NONBLOCK\|SOCK_CLOEXEC)` 置双标志；`rustix` `socket_with`/`socketpair`/`pipe_with`/`eventfd`/`accept`/`acceptfrom`/`accept_with`/`acceptfrom_with`；`nix-0.32` `pipe2`/`socket`/`socketpair`/`accept4` 与 `termios` 标志位（`ONLCR`/`OCRNL`/`ONOCR`/`ONLRET`/`TOSTOP`/`FLUSHO`/`PENDIN`/`NOFLSH`/`IMAXBEL`，非 tty stdin）；`cc` `<stdatomic.h>` `atomic_fetch_add=42` + `<regex.h>` 匹配/不匹配（独立 `cc-probe` 亦输出 `cc-probe OK`） |
| `crates/nix-0.32 --lib --all-features` | **14/14 PASS** | `-Zpanic_abort_tests`、`--test-threads=1`，双基线 `check-elf.py` PASS，`finished in 0.04s` |

测后核查：板端 `/tmp` 临时目录清空、`ps` 无孤儿测试进程、`VPROC_EXIT_FORCE=0`。

## 后续验证：双板闭环、重型应用对标、`panic=unwind` 与 `x86_64` 离线支持

### Wave 1：3.9.1 LTS 补测、`cmake_builder` 修复、`reqwest 0.13` 与重型应用对标

#### 1. RK3568J（SylixOS 3.9.1 LTS）回归补测与 `cmake_builder` 修复

- `verify-probe`（10 组 + `--exec-test`，debug `11,250,376 B`）：10/10 PASS（含 `ttyname_r` 返回 `int` `ENOTTY=25` 与双基线解码单测；3.9.1 LTS 上 `tcgetattr(stdin)` 与 `tcgetattr(/dev/null)` 均返 `ENOSYS` 而非 `ENOTTY`；`--exec-test` 输出 `0 0 0 /dev/null`，`0.166s`）。
- `cc-probe`（剥离官方工具链 PATH + 符号链接 `SYLIXOS_CC`，`-Werror -Wconversion`，`1,087,952 B`，5.06s）：`check-elf.py` PASS，板端输出 `cc-probe OK (atomic=42)`。
- `crates/nix-0.32 --lib --all-features`（`2,040,448 B`）：`check-elf.py` PASS，板端 `--test-threads=1` **14/14 PASS**（`0.27s`）。
- `AWS_LC_SYS_CMAKE_BUILDER=1`（CMake `4.3.4`）：修复前 `crates/aws-lc-sys/builder/cmake_builder.rs` 未设置 `CMAKE_SYSTEM_PROCESSOR`，`aws-lc` 落入 `generic`（0 个 `.S.o`），双基线 `check-elf.py` 报 51 个唯一未定义动态符号；补传 `cmake_cfg.define("CMAKE_SYSTEM_PROCESSOR", target_arch());` 后产出 **114 个 `.S.o`**（`5,082,464 B`），`check-elf.py` PASS，3.9.1 LTS 实测 `aws-lc-cmake-probe PASS` 及 CMake 构建版 `regression-suite`（`3,488,064 B`）14/14 + `--exec-test` PASS。

#### 2. `reqwest 0.13.6` + `rustls 0.23.49`（`aws-lc-rs`）双板闭环

- RK3568J（3.9.1 LTS，debug `79,996,504 B`，`rustls-platform-verifier 0.7.1`）：`default-env`（`2.294s`）与 `--clear-env`（`2.278s`）均通过本地自签 `200 OK HTTP/2.0`、无 CA 拒连、公网 `native-roots` `certs=138 example.com -> 200 OK HTTP/2.0 (577B)`。
- RK3588（3.9.0 ECS，release `10.20 MiB` / `10,691,296 B`）：本地自签 `200 OK HTTP/2.0`（`322 ms`）、未信 CA 拒连（`15 ms`）、`SSL_CERT_FILE=<ca>` + 无效 `SSL_CERT_DIR` `200 OK HTTP/2.0`（`487 ms`）；公网 `native-roots` 默认环境 `example.com` `200 OK HTTP/2.0`（`1,182 ms`）、`www.baidu.com` `200 OK HTTP/1.1`（`558 ms`）；`--clear-cert-env` 下 `example.com` `200 OK HTTP/2.0`（`1,812 ms`）、`www.baidu.com` `200 OK HTTP/1.1`（`491 ms`）。

#### 3. `tests/regression-suite` 与 `tools/run-regression.py` 双板 5/5 PASS

- 两板通过 `tools/run-regression.py --suite all --exec-test`（`m0-smoke`、`m3-demo`、`realworld-app --self-test`、`regression-suite` 14/14 + `--exec-test`、`std-suite`）均 **5/5 PASS**，双基线 `check-elf.py` 全过（`baseline_syms=8647`），测后 `/tmp` 零残留、`VPROC_EXIT_FORCE=0`。
- `realworld-app --self-test`：`total_http_requests=83`（RK3568J `5,418 ms`，RK3588 `5,485 ms`）。
- 验证期捕获并记录两项内核差异：`eventfd` 非阻塞空读在双基线均调用 `_ErrorHandle(EAGAIN); return (0);`（`eventfdDev.c`）；3.9.1 LTS 非 tty `tcgetattr` 返 `ENOSYS`。

#### 4. RK3588（SylixOS 3.9.0 ECS）重型应用与本机 Linux（x86_64）对标

所有 4 个 ELF 均零新增补丁通过双基线 `check-elf.py`（`ripgrep 16.0.0` 自带 `Cargo.lock` 锁 `libc 0.2.191`，需先 `cargo update -p libc` 命中 `0.2.192`）：

| 指标 | SylixOS 3.9.0 ECS (RK3588 arm64, 8C) | Linux Host (x86_64) |
|---|---|---|
| 体积 `rg` / `rusqlite` / `redb` / `tls-server` | `3.53` / `3.01` / `2.24` / `10.34 MiB` | `3.66` / `2.69` / `1.78` / `9.51 MiB` |
| `ripgrep 16.0.0`（201 文件 / 13.2 MB，`rg --version` RTT 中位 `77.0 ms`） | literal `317.0 ms` / regex `319.6 ms` / `--mmap` `131.9 ms` / `--no-mmap` `140.2 ms` / `-j8` `311.6 ms` / `-j1` `315.5 ms`（`BIG_MATCH_=1238`） | literal `16.1 ms` / regex `5.4 ms` / `--mmap` `2.7 ms` / `--no-mmap` `3.0 ms` / `-j8` `5.3 ms` / `-j1` `4.9 ms` |
| `rusqlite 0.44.0` WAL（20k ins / 2k q / 2w+4r 3k ops） | `156,706 rows/s (127.6 ms)` / `27,809 qps (71.9 ms)` / `23,239 ops/s (129.1 ms)`，`integrity=ok`，连跑 3 轮 `Δ=0` | `646,659 rows/s (30.9 ms)` / `290,127 qps (6.9 ms)` / `31,352 ops/s (95.7 ms)` |
| `rusqlite 0.44.0` DELETE | `137,181 rows/s (145.8 ms)` / `7,603 qps (263.0 ms)` / `9,971 ops/s (300.9 ms)`，`integrity=ok` | `596,304 rows/s (33.5 ms)` / `209,972 qps (9.5 ms)` / `16,178 ops/s (185.4 ms)` |
| `redb 5.0.1`（20k ins / 5k q / 2w+4r 3k ops） | `268,100 rows/s (74.6 ms)` / `1,424,168 qps (3.51 ms)` / `65,490 ops/s (45.8 ms)`，abort+reopen PASS | `675,090 rows/s (29.6 ms)` / `4,686,356 qps (1.07 ms)` / `65,809 ops/s (45.6 ms)` |
| `tls-server`（`axum 0.8.9` + `rustls 0.23.49`）c=32 / 3000 reqs（H2 100%, err=0） | `2,467.2 RPS`（p50 `6.24 ms`, p95 `8.48 ms`, p99 `618.0 ms`） | `27,747.4 RPS`（p50 `0.65 ms`, p95 `1.06 ms`, p99 `42.5 ms`） |
| `tls-server` c=64 / 4000 reqs（H2 100%, err=0） | `3,277.6 RPS`（p50 `11.77 ms`, p95 `15.86 ms`, p99 `472.0 ms`） | `43,154.7 RPS`（p50 `0.97 ms`, p95 `1.56 ms`, p99 `27.3 ms`） |
| 内存 / fd / 线程（空载→b1→b2） | `fd=8→8→8`、`thr=+5→+5→+5`、`phys=+17.4→+18.3→+18.8 MiB`、`kern=+1.38 MiB` | `fd=10→10→10`、`thr=5→5→5`、`VmRSS=5.85→8.26→8.72 MiB` |
| `SIGTERM` 优雅停机 | `exit_code=0, signal=0, raw_status=0`，`total_reqs=7000`，`kern/thr/evt Δ=0` | `rc=0`，`0.8 ms`，`total_reqs=7000` |

### Wave 2A：`panic=unwind` 切换与双板实测

- **Phase 1 最小探针**（`1,260,024 B`，0 `PT_TLS`，0 `PT_GNU_EH_FRAME`，0 outline atomics，双基线 `check-elf.py` PASS）：两板实测 `__gnu_unwind_object_mutex` 非空、`single_thread_catch_and_drop`、`nested_and_resume_unwind`、`child_thread_panic`、`backtrace_capture`（`forced_status=Captured, len=138`）、`c_unwind_cross_frame`、`concurrent_unwind_stress`（8×1000，`caught=8000, drops=16000`）全部 PASS；RK3568J（`31.67s`）与 RK3588（`18.72s`）运行前后 `phys`/`kern`/`thr`/`evt` 均 `Δ=0`。
- **Phase 2 默认策略切换**：`aarch64_unknown_sylixos.rs` 切换 `PanicStrategy::Unwind`（保持 `eh_frame_header: false`），`tools/sylixos-test-runner.py` 在 `auto` 模式下识别 unwind ELF 并走 `native` 执行原生 `#[should_panic]`；`m0-smoke`（`#![no_std]` + `panic = "abort"`）在 `tools/run-regression.py` 使用 `-Z build-std=core,alloc`。两板实测 5 套件 + 2 个 `cdylib`（`libcdylib_smoke.so`、`libcdylib_plugin.so`）全部 PASS（`regression-suite` 新增 `check_panic_unwind` 后 15/15 + `--exec-test` PASS），`Δ=0`。

以下为 7 个上游 `panic=unwind` 测试 ELF 在双板无 `-Zpanic_abort_tests`（`mode=native`）下的实测结果：

| 测试组 | RK3568J (3.9.1 LTS) | RK3588 (3.9.0 ECS) | 说明 |
|---|---|---|---|
| `alloctests`（`sort::tests::*(panic\|violate)`） | `112P / 0F / 0I`（`25.25s` + `7.70s`） | `112P / 0F / 0I`（`1.10s` + `14.72s` + `3.59s`） | `panic_observable_is_less` (16) + `violate_ord_retain_orig_set` (48) + `panic_retain_orig_set` (48) 全绿 |
| `std-test-sync` | `336P / 0F / 1I`（`15.65s`，`--skip test_rwlock_max_readers`） | `336P / 1F / 1I`（`93.82s`，全量） | 原 14 项 `panic=abort` 失败中 13 项转绿；`rwlock::test_rwlock_max_readers` 超时（`exit=137`），根因：`rust/library/std/tests/sync/rwlock.rs:908-938` 未将 `sylixos` 列入 `(1<<30)-2`，落入 `u32::MAX` |
| `std-lib-tests`（`io::stdio::tests::panic_doesnt_poison`） | `1P / 0F / 0I`（`0.01s`） | `1P / 0F / 0I`（`0.01s`） | 转绿 |
| `parking-lot-lib-tests`（全量 89 项） | `89P / 0F / 0I`（`38.56s`） | `89P / 0F / 0I`（分模块复跑） | 原 9F 全部转绿；RK3588 首轮全量直跑时遭遇板端重启（`dmesg` `6.76s` 处见 `node` 在 `__vmmCtxGlobalPgdUpdate`/`ptmalloc_abort_hook` 崩退），随后逐项复跑 9 项 unwind 用例及分模块全量 89 项（`once` 5 + `mutex` 30 + `rwlock` 23 + `condvar::tests` 16 + `condvar::webkit_queue_test` 15）均通过且未复现重启 |
| `tempfile-tempdir` | `10P / 0F / 0I`（`0.12s`） | `10P / 0F / 0I`（`0.06s`） | `dont_double_panic`、`test_rm_tempdir_threading` 2 项转绿 |
| `nix-032-lib-tests` | `14P / 0F / 0I`（`0.06s`） | `14P / 0F / 0I`（`0.04s`） | 全绿 |
| `rustix-lib-tests` | `23P / 4F / 0I`（`0.13s`） | `23P / 4F / 0I`（`0.08s`） | 原跳过的 2 项 `#[should_panic]` 原生通过；4F 仍为 `buffer::tests::*` 宿主机路径 `NotFound` |

双架构重建后（Wave 2B），ARM64 `regression-suite`（`3,672,448 B`）在两板再次复测均 **15/15 PASS + `--exec-test` PASS**。

### Wave 2B：`x86_64-unknown-sylixos` 离线交叉支持与边界

- 目标基线：SylixOS 3.6.5 LTS `X86_64/Release`（默认 signed `char`、`wchar_t = c_int`、`-mno-red-zone`、`-mlong-double-64`、`max-page-size=4096`、`ptmalloc3` `MALLOC_ALIGNMENT=8`、`TlsModel::Emulated`、`PanicStrategy::Unwind`）；因 `x86_64-sylixos-elf-gcc` 默认 `*link:` spec 为空，`tools/x86_64-sylixos-rust-ld` 显式传入 `-Wl,-shared -shared`。
- 三基线 `tools/abi-probe/run.py`（均 0 错、100% 审计）：
  - `x86_64`：`rodata=3922 layout_err=0 sig_err=0 (fns=445, shims=3, statics=2) dyn_err=0 (syms=10010) audited=1535/1535 (100.0%, auto=97.39%)`
  - `aarch64` `ecs365`：`rodata=3923 layout_err=0 sig_err=0 dyn_err=0 (syms=8669) audited=1539/1539 (100.0%, auto=97.4%)`
  - `aarch64` `ecs390`：`rodata=3952 layout_err=0 sig_err=0 dyn_err=0 (syms=9215) audited=1539/1539 (100.0%, auto=97.79%)`
- `tools/check-elf.py --arch x86_64`（6/6 PASS，均 `ELF64 / X86-64`、`PT_TLS: NONE`、含 `DT_INIT`/`DT_FINI`）：`m0-smoke`、`std-suite`、`m3-demo`、`realworld-app`、`x86-ring-bin`（`needed=['libvpmpdm.so', 'libcextern.so']`）与 `libcdylib_plugin.so`（`needed=['libcextern.so']`）。
- 生态与边界：其余核心补丁 crate 与 `ring 0.17.14` 离线编译通过（补丁 crate 清单已于 Wave 1 淘汰冗余的 `crates/terminal_size` 收敛为 25 个：上游未修改 `terminal_size 0.4.4` 经 `crates/rustix` 在 `aarch64` 与 `x86_64` 双架构零错编译通过）；`aws-lc-sys 0.48.0` 暂缺 `x86_64_unknown_sylixos` 预生成绑定（`tests/regression-suite` 在 `x86_64` 止步于 `aws-lc-sys` bindgen）；无 x86_64 真机板卡，未做板端实测。

## 架构收敛、证据链升级与原语级微基准（`tests/microbench`）

### 1. 证据链与离线验证升级

- **可复现构建与分发清单**：工具链输出路径统一收敛至 `dist/sylixos-rust-toolchain`（原生 Rust `sylixos-rust-ld` 取代 Python 包装脚本，消除目标 `libstd-*.so` 的 `DT_RPATH` 与宿主路径泄漏，tarball 由 `300.0 MiB` 压缩至 `222.27 MiB`），随包生成 `dist/sylixos-rust-toolchain/MANIFEST.json` 记录提交 SHA、上游 `BASE_REVS`、宿主 ELF `GLIBC` 硬门槛、工具版本与核心产物 SHA-256。
- **仓内生态同步与无板 CI**：新增 `crates/UPSTREAM.toml`、`patches/crates/` 与 `tools/crates-sync.py` 管理 25 个补丁 crate（已验证淘汰 `crates/terminal_size`）；新增 `.github/workflows/ci.yml` 与离线负向夹具 `tools/self-test.py`（覆盖 `check-repo.py`、`check-elf.py`、`abi-probe/run.py` 的正/负向用例，零外部依赖即可运行）。
- **板端回归原始日志与状态快照 diff**：`tools/run-regression.py` 新增 `--log-dir <dir>` 为每个套件自动落盘构建/校验/运行原始 stdout 与 stderr 日志及总览 `manifest.json`；测后残留判据由原先仅检查 `reg_` 前缀升级为运行前后 `/tmp` 全量目录项、`sydb` workspace 与 `ps`/`proc_status` 进程表快照差集，`truncated=True` 或 `sydb` 不可用一律 fail-closed。
- **静态校验加固**：`tools/abi-probe/run.py` 与 `tools/check-elf.py` 改用 `readelf -W --dyn-syms` 并过滤 `HIDDEN`/`INTERNAL` 符号，补齐 `FUNC`/`OBJECT` 类型校验、`cdylib` 对 `libvpmpdm.so` 提供方隔离、`DT_NEEDED` 白名单、`--sysroot`/`--extra-lib`（放行 `-C prefer-dynamic`）、`DT_RPATH`/`RUNPATH`、`PT_INTERP`、可执行 `PT_GNU_STACK`、ARM64 内联 LSE 拦截与 `--strict-release` 宿主路径检测。

### 2. 双板原语级微基准基线（`tests/microbench --quick --json`）

以下为 Wave 1 期间双板与 Linux x86_64 宿主对照实测基线（工具链重建前的瘦身验证基线；所有测试在 `VPROC_EXIT_FORCE=0` 下完成且测后零残留）：

| 原语维度 | 指标 | RK3568J (3.9.1 LTS, 4C) | RK3588 (3.9.0 ECS, 8C) | Linux Host (x86_64) | 关键结论 |
|---|---|---|---|---|---|
| **`poll` O(n) 空轮询** | 16 / 128 / 512 / 1024 fds mean | `142.9 / 1167.0 / 4693.4 / 10062.7 µs`（`8.93–9.83 µs/fd`） | `74.3 / 847.1 / 4868.6 / 10087.9 µs`（512–1024 fds `9.51–9.85 µs/fd`） | `0.26 / 2.35 / 8.86 µs`（16/128/512 fds，`0.016–0.018 µs/fd`） | SylixOS 基于 `pselect` 扫描，慢约 500x，1024 fds 单次破 `10 ms` |
| **`emutls` 读写** | `tls_read` / `tls_rw` vs `stack_cell` | `57.32 / 59.06 ns` vs `4.27 ns`（`13.41x`） | `48.07 / 28.90 ns` vs `1.84 ns`（`15.7–26.2x`） | `0.392 ns` vs `0.392 ns`（`1.00x`） | 模拟 TLS 受 `pthread_getspecific` 路径开销主导 |
| **`emutls` 线程析构** | 24 线程 bare vs `+8 Drop TLS` | `3788.8 µs` vs `3823.1 µs`（`+34.3 µs`，`192/192` 析构） | `2351.0 µs` vs `2466.0 µs`（`+115.0 µs`，`192/192` 析构） | — | TLS 析构顺序与释放完整，增量开销可控 |
| **`vutex` 锁竞争** | 无竞争 `Mutex` / `Condvar` 半往返 / 2-4-8T 竞争 | `22.5 ns` / `2.57 µs` / `144.9, 157.7, 134.6 ns/op` | `21.8 ns` / `2.43 µs` / `90.0, 116.2, 101.7 ns/op` | — | 基础无竞争快速路径开销接近原生原子 CAS |
| **`vutex` 惊群放大** | waiters = 2 / 4 / 8 放大系数与唤醒延迟 | `2.00x / 4.00x / 8.00x`（`post 1.98/2.70/4.10 µs`, `wake 5.83/8.83/10.36 µs`） | `2.00x / 4.00x / 8.00x`（`post 1.59/2.16/3.76 µs`, `wake 5.13/7.29/13.96 µs`） | — | 受内核 `_VutexWakeQueue` 无单唤醒参数制约，实证全量惊群 |
| **`MIN_ALIGN=8` 对齐开销** | `align(8)` vs `align(16)`（16B–4KiB + `Box(32B)`） | `1522–1526 ns` vs `1565–1571 ns`（`1.027–1.031x`，+3%） | `1840–1891 ns` vs `1982–2033 ns`（`1.057–1.082x`，+6–8%） | ~`6 ns` | 瓶颈为 `ptmalloc3` 单次分配/释放本体（慢 250–300x），`MIN_ALIGN=8` 额外惩罚仅 3%–8% |
