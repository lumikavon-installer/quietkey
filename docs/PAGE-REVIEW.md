# QuietKey 逐页功能复核与修正记录

## 结论与范围

本轮按页面导航完成 **14 个视图、14 个独立页面 subagent** 的功能复核，并增加一个独立集成复核 subagent。确认的问题已修正；最终源码通过 **155 项 Vitest/JSDOM 测试、14 项 Chrome/Playwright 流程、TypeScript 检查、生产构建和格式检查**。前端验证结论为 **PASS**。

项目使用 `src/App.tsx` 的组件状态导航，没有 URL 路由。欢迎、创建、解锁由会话阶段及 Auth 内部状态控制；详情与编辑是条目页的子视图；收藏使用独立导航状态。因此按用户可达视图计为 14 页。

本轮为本地 `e2e` 验证，只使用现有虚构数据 fixture，不访问真实密码库。上述通过结论限定于前端及测试桥接行为，**不能据此认定原生桌面产品已完成发布验收**。

## 页面覆盖

下表的“通过”指本轮组件回归及相关浏览器流程通过，页面子报告中的失败数保留为修复前复现记录。

| 视图 / 状态入口             | 页面 subagent | 复核与修正重点                                                         | 最终结果 | 初审报告                                          |
| --------------------------- | ------------- | ---------------------------------------------------------------------- | -------- | ------------------------------------------------- |
| 欢迎 / 无库、未创建         | welcome       | 首次引导、恢复入口、重新创建时恢复密码掩码                             | 通过     | [welcome](../evidence/page-review/welcome.md)     |
| 创建 / Auth.creating        | create        | 名称与主密码 UTF-8 上限、确认、Unicode、忙碌防重、清除旧错误           | 通过     | [create](../evidence/page-review/create.md)       |
| 解锁 / 已有库、锁定         | unlock        | 错误重试、锁定时拒绝旧响应、恢复时背景禁用、库移除后刷新状态           | 通过     | [unlock](../evidence/page-review/unlock.md)       |
| 全部条目 / entries          | entries       | 搜索、排序、分页、筛选空态、过期自动刷新、清除被过滤的详情             | 通过     | [entries](../evidence/page-review/entries.md)     |
| 收藏 / favorites            | favorites     | 新建默认收藏、取消收藏后清除详情、筛选与收藏空态                       | 通过     | [favorites](../evidence/page-review/favorites.md) |
| 条目详情 / selected         | details       | 密码限时隐藏、复制、删除确认、快捷锁定、失败重试、窄屏聚焦             | 通过     | [details](../evidence/page-review/details.md)     |
| 条目编辑 / editor           | editor        | 分组及收藏默认值、字段保留、UTF-8 字段限制、日期、焦点返回、忙碌防重   | 通过     | [editor](../evidence/page-review/editor.md)       |
| 分组 / groups               | groups        | 计数、增删改、删除保留条目、组内新建、搜索空态、独立操作清错           | 通过     | [groups](../evidence/page-review/groups.md)       |
| 密码生成器 / generator      | generator     | 长度和字符集、参数变更清空输出、请求期间冻结参数、复制与迟到响应       | 通过     | [generator](../evidence/page-review/generator.md) |
| 导入 / import               | import        | CSV/XML/KDBX、标题列 nullable 契约、映射、覆盖策略重新确认、取消及过期 | 通过     | [import](../evidence/page-review/import.md)       |
| 备份恢复 / backups、Restore | backups       | 备份回执、失败清除旧成功提示、恢复密码及确认、取消、背景隔离           | 通过     | [backups](../evidence/page-review/backups.md)     |
| 设置 / settings             | settings      | 范围、主题、冲突、成功提示、主密码修改、锁定后的迟到响应               | 通过     | [settings](../evidence/page-review/settings.md)   |
| 安全检查 / security         | security      | 四类切换、分页、版本更新、取消结束加载、错误重试、跳转详情             | 通过     | [security](../evidence/page-review/security.md)   |
| 帮助 / help                 | help          | 说明与契约、跨页 Ctrl/⌘ K/N、全局 Ctrl/⌘ L、平台提示、窄屏导航         | 通过     | [help](../evidence/page-review/help.md)           |

页面任务编号及原始 jobId 见 [机器可读报告](../evidence/page-review/test-report.json)。

## 修正后的行为

1. **创建及输入边界**：返回欢迎页再进入创建会重置显示密码状态与旧错误。名称按 128 UTF-8 字节验证，主密码按 12 个 Unicode 码点下限及 4096 UTF-8 字节上限验证；不改写密码的空格或 Unicode。
2. **条目创建上下文**：组内新建默认使用当前分组；收藏页新建默认勾选收藏。编辑既有条目继续保留条目自身字段。
3. **列表与详情一致性**：搜索、筛选或取消收藏后，已排除条目的详情和操作立即移除。筛选无结果与空库、无收藏分别显示明确提示。到期筛选在下一个到期时间刷新。
4. **编辑及日期**：条目字段字节限制与 Rust model 对齐；分组名按 512 UTF-8 字节验证。修正 JavaScript 将 00–99 年解释成 1900–1999 年的问题，阻止保存原生范围外的到期时间。
5. **弹窗与快捷键**：窗口捕获阶段处理 Ctrl/⌘ L，弹窗内也可以锁定。弹窗关闭后返回入口焦点；背景不能操作。Ctrl/⌘ K/N 可从帮助和其他工具页进入搜索/新建，弹窗中不触发这两个导航快捷键。
6. **窄屏详情**：详情加载完成后滚动并聚焦到详情区域，避免留在长列表之前。
7. **生成器**：修改长度或字符类别会清空旧密码并禁用复制；生成或复制期间冻结参数，避免旧参数结果与当前设置混淆。
8. **导入**：切换重复处理策略会清除已审核勾选；标题列为原生 `null` 时不能应用映射，类型声明与原生契约一致。
9. **备份与设置反馈**：开始新操作时清除上次成功回执，失败后不再同时展示旧的绿色成功信息。
10. **错误恢复**：详情及安全检查增加页内重试；安全检查取消后结束加载。仅解锁遇到 `NOT_FOUND` 时刷新库存在状态，避免普通条目缺失影响认证状态。
11. **分组及提示**：新建、重命名、删除分组打开时清除旧错误；分组搜索无结果使用搜索空态；锁定与搜索提示同时展示 Ctrl/⌘。

## 独立集成复核及补充修正

[独立集成报告](../evidence/page-review/integration-review.md) 额外复现了 **INT-01**：窄屏打开弹窗后拉宽窗口，Modal 恢复历史 `inert` 值会使宽屏侧栏失去交互能力。这是复核中间版本的真实回归，初始报告按原样保留。

最终实现通过 React portal 将弹窗渲染到 `document.body`，背景隔离作用于应用根节点，响应式侧栏继续独立维护自己的状态，避免两个状态所有者写同一属性。新增两项浏览器用例分别验证 **390→1100px** 和 **1100→390px**：弹窗打开期间背景不能聚焦，关闭后宽屏导航可用、窄屏导航仍保持关闭，且能继续进入分组页。两项均已包含在最终 14 项浏览器通过结果中，INT-01 已解除。

## 最终执行证据

| 检查                  | 结果                                       | 证据                                                                         |
| --------------------- | ------------------------------------------ | ---------------------------------------------------------------------------- |
| 原始基线              | 65/65 测试、构建通过                       | [baseline-check.log](../evidence/page-review/baseline-check.log)             |
| 最终 DOM 回归         | 19 个文件，155/155 通过；较基线新增 90 项  | [final-verified-check.log](../evidence/page-review/final-verified-check.log) |
| TypeScript 与生产构建 | `tsc -b && vite build` 通过                | 同上；生成 `dist/`                                                           |
| 最终 Chrome 流程      | 14/14 通过，16.5 秒；较原有 4 项新增 10 项 | [e2e-clean.log](../evidence/page-review/e2e-clean.log)                       |
| 格式检查              | `npm run format:check` 通过                | [format-verified.log](../evidence/page-review/format-verified.log)           |
| 原生浏览器逐页遍历    | 9 个工作区页面遍历并保存截图               | [截图及运行证据目录](../evidence/page-review/)                               |
| 独立集成复核          | 发现并修正 INT-01                          | 独立报告及最终两条跨断点 E2E                                                 |

浏览器自动化覆盖欢迎/创建/解锁、全部工作区页面、详情、编辑、分组新建、收藏增删、生成器、导入确认、恢复及备份、设置主题、安全检查跳转、帮助快捷键和窄屏焦点。工作区页面均检查横向溢出；桌面及 390×844 视口通过。

原生浏览器截图 `page-0.png` 至 `page-8.png` 依次对应全部条目、收藏、分组、生成器、导入、备份、安全检查、设置、帮助。工具返回的 artifactVerification 确认这些截图已保存。窄屏截图为 `narrow-help.png`；原有浏览器套件同时保存欢迎、解锁、条目详情及窄屏截图。

初始组件失败、浏览器失败和调试记录没有覆盖删除。`first-fix-tests.log`、`final-check.log`、`e2e.log` 等属于中间版本，不是最终状态；`e2e-final.log` 是开发服务器缓存编辑中间代码时的失败记录。重启本次拥有的 1437 开发服务后，检查返回的转换模块确实含最终 portal 容器参数，再产生最终 `e2e-clean.log`。一次原生浏览器批量脚本达到单次 25-call 限额，已完成的 5 张截图得到保存验证，其余 4 页分批完成；未把失败脚本整体记作通过。

## 环境与复现

- 工作区：`D:/Desktop/quietkey`；当前目录没有 `.git`，未创建提交。
- Windows，Node 24.12.0，npm 11.7.0；依赖按现有锁文件通过 `npm ci --ignore-scripts --no-audit --no-fund` 安装，没有更改依赖版本。
- Node 低于声明的 24.19+ 要求，安装时产生 engine 警告；上述实际检查仍完整通过。正式复现建议使用项目声明的支持版本。
- 使用系统安装的 Chrome；原生 agent-browser 默认缓存浏览器连接失败后，显式选择系统 Chrome 恢复。
- 原 1420 端口被其他项目占用，因此本轮只使用自己启动的 1437 服务，没有停止或修改其他项目服务。配置现支持 `QUIETKEY_E2E_PORT`，默认仍为 1420。
- LSP 工具未提供可用的补充诊断结果；TypeScript 编译器检查已通过，没有把缺失的 LSP 工具记作通过。
- `SOURCE-TRANSFORMS.json` 原有数组排版不符合格式检查，本轮仅做格式规范化，未改其数据值。

```powershell
npm ci
npm run check
npm run format:check
$env:QUIETKEY_E2E_PORT = "1437"
$env:CHROMIUM_PATH = "C:/Program Files/Google/Chrome/Application/chrome.exe"
npm run test:e2e -- --workers=2
```

## 验证边界

本轮没有重跑 Rust/真实服务集成、原生 Tauri IPC/WebView、系统文件对话框、真实加密备份落盘、系统剪贴板、系统睡眠或锁屏联动。这些是原生验收范围，不计入 169 项前端自动化测试的通过数。没有访问真实库、发送外部消息、执行生产部署或操作真实凭据。

最终机器报告的 `release_gate: pass` 仅表示本轮前端功能回归通过。原生产品发布就绪状态为 **未评估**，已有原生验收边界继续适用。
