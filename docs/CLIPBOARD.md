# 剪贴板恢复实现与验证边界

## 调用接口

`src-tauri/src/clipboard.rs` 提供不依赖 GUI 的 `ClipboardBackend` trait 和
`OwnedClipboard<B: ClipboardBackend>`。支持 `Box<dyn ClipboardBackend>`，便于
应用服务与 fake 测试复用同一条所有权逻辑。

```rust
pub trait ClipboardBackend: Send {
    fn write(&mut self, text: &str) -> quietkey_core::error::Result<()>;
    fn read(&mut self) -> quietkey_core::error::Result<String>;
    fn clear(&mut self) -> quietkey_core::error::Result<()>;
}

OwnedClipboard::new(backend);
clipboard.copy(zeroize::Zeroizing::new(text), std::time::Duration::from_secs(30))?;
clipboard.tick()?;
clipboard.clear_owned()?;
```

`copy` 接受最多 65,536 字节内容以及闭区间 5–120 秒 TTL。无效参数返回
`INVALID_INPUT`，不访问 backend，也不改变现有 lease。`ArboardBackend::new()`
和 `Default` 仅在 `desktop` feature 下提供，懒初始化，不在构造时访问剪贴板。

此模块不知道当前密码库或用户会话。AppService 必须在每次复制前验证当前会话仍
解锁且 session token 有效，并串行化服务状态与复制的操作顺序。不能绕过服务直接
向前端开放 backend。锁定与正常退出应显式调用 `clear_owned()`，展示或记录不含
敏感值的错误；不能依赖析构函数替代可观察的清理结果。

## 失败与重试语义

1. 写入前记录新 generation、新内容的 SHA-256 摘要，以及上一自有内容的摘要。
   所有权记录最多只有两个摘要，不保存额外明文。
2. 写入成功后只保留新摘要和新到期时间，丢弃上一摘要。
3. 写入失败不能推断系统值未改变，例如文本写入成功后，历史排除标记仍可能失败。
   因此立即尝试读取当前值；匹配任一候选摘要才调用清除。
4. 读失败或清除失败均返回错误，保留原候选与 generation。清理错误优先返回，不能
   被原始写入错误掩盖；清理成功后仍向复制调用者返回原始写入错误。
5. 未解决的失败写阻止直接再次写入。下一次复制先尝试清理，仍失败则拒绝此次写入。
   不因连续请求扩展候选数量。每次调用只尝试一次，没有内部忙等或无限重试循环。
6. `tick()` 总是检查当前 lease 的期限，旧定时器触发不会沿用旧副本的到期时间。
   自动清理失败后至少等待一秒才再次自动尝试；显式复制、锁定、退出清理可立即
   尝试。不能因达到一个任意失败次数就丢弃仍待处理的摘要。
7. 当前读取内容不匹配任一候选时，不调用清除并解除 lease。读取回来的临时字符串
   立即包装成 `Zeroizing<String>`，复制输入也由 `Zeroizing<String>` 持有。

## 必须诚实保留的限制

- arboard 的读取与清除是两个独立调用，没有原子的 compare-and-clear。其他进程
  在读取后、清除前改变剪贴板时仍存在竞争；这里是尽力清除，不能保证绝不影响
  竞争期间写入的外来内容。
- 摘要证明的是内容相同，不是操作系统的来源身份。如果其他应用复制了完全相同的
  文本，不能仅凭摘要区分其来源。一般不同内容的外来覆盖会被保留。
- Windows 使用 arboard `exclude_from_monitoring()`，Linux 使用
  `exclude_from_history()`。这些是平台/桌面约定的排除标记，第三方管理器未必遵守。
  它们不撤回已经进入历史、同步到其他设备或被其他程序读取的内容。
- 清除当前剪贴板不等于删除历史、云剪贴板或其他程序的副本。进程崩溃、强制终止、
  OS 不可访问、退出时清理失败也不能承诺成功清除。
- `Zeroizing` 仅尽力清零本模块持有的临时内存；不声称可以清零 OS、arboard 或外部
  程序维护的全部副本。
- 该模块的 unit tests 不验证 AppService 的身份/会话检查；服务应通过其实际分发
  路由独立测试这些检查，而非从剪贴板测试推断它们成立。

## 本次实际验证（2026-10-16 UTC）

重建工作区中执行，没有继承旧工作区的通过结论：

```sh
source scripts/env.sh
cargo test -p quietkey-desktop --no-default-features --lib clipboard::tests -- --nocapture
rustfmt --check --edition 2021 src-tauri/src/clipboard.rs
cargo clippy -p quietkey-desktop --no-default-features --lib --tests -- -D warnings
```

结果：18 passed，0 failed，0 ignored；上述格式检查与 headless Clippy 均通过。
全数使用内存 fake backend 和虚构字符串，
未读取或修改真实系统剪贴板、真实密码或用户配置。覆盖：

- 构造与无 lease 清理不访问 backend；Box trait 分发复用同一路径
- TTL/大小拒绝不改变已有值或 lease
- 锁定式主动清理；当前到期清理；新副本不受旧期限影响
- 外来值保护；成功后丢弃旧摘要；旧 generation 不清新内容
- 写入前/后失败；读失败保留两种候选；清理失败显式返错并重试
- 失败后被外来内容覆盖；清除已发生但返回错误时的后续保护
- 32 轮失败下仍阻止新写且最多两个候选；恢复后可重新复制
- 自动重试间隔与每个到期 tick 最多一次尝试

Windows/Linux 原生剪贴板、系统/第三方历史行为、跨进程竞争、真实退出和桌面会话
联动均未在这些测试中执行。headless 测试成功不能替代原生目标平台验收。
