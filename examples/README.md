# 示例导航

从仓库根目录运行。首次使用可按计数器、信号与槽、共享状态、多页面的顺序阅读。

| 分类 | 示例 | 学习目标 | 启动方式 |
| --- | --- | --- | --- |
| 入门 | [minimal](minimal/README.md) | 窗口、状态、事件与视图 | `cargo run -p minimal --locked` |
| 控件连接 | [信号与槽](widgets/src/pages/signals.rs) | 一对多连接、转换、过滤、自动解绑 | `cargo run -p widgets --locked -- cpu --page signals` |
| 共享状态 | [状态与绑定](widgets/src/pages/bindings.rs) | 跨页预览、双向绑定、后台保存 | `cargo run -p widgets --locked -- cpu --page bindings` |
| 多页面 | [pages](../crates/zui/examples/pages.rs) | 共享状态、页面草稿、导航与返回结果 | `cargo run -p zui --example pages --locked` |
| 综合示例 | [设备配置](../crates/zui/examples/device-panel.rs) | 条件组件、表格校验与后台任务 | `cargo run -p zui --example device-panel --locked` |
| 控件查询 | [widgets](widgets/README.md) | 控件、状态绑定、后台任务和图表监控 | `cargo run -p widgets --locked` |
| 完整应用 | [rich-editor](rich-editor/README.md) | 编辑事务、文档版本与 Markdown 投影 | `cargo run -p rich-editor --locked` |
| 扩展集成 | [custom-widget](custom-widget/README.md) | 自定义仪表与滑块共享一个字段 | `cargo run -p custom-widget --example linked --locked` |
| 扩展集成 | [opengl](opengl/README.md) | 原生 GL 内容与资源生命周期 | `cargo run -p opengl --locked` |

## 运行约定

`minimal`、`device-panel` 和 `pages` 默认只启用 Vello GPU。`widgets`、`rich-editor` 和 `opengl` 默认启用 Vello GPU 和 CPU，省略参数时选择 GPU。`custom-widget` 的 `linked` 示例固定使用 Vello CPU。

`device-panel` 使用编译时启用的默认引擎，不解析运行参数。除 `linked` 和 `device-panel` 外，其余示例均支持 `gpu`、`cpu`、`skia`、`skia-metal`（仅 macOS）和 `skia-opengl`。用 `--no-default-features --features` 指定要编译的窗口后端。启用多个后端时，在 `--` 后先写后端名，再写示例选项。

```sh
# 仅启用 Skia CPU
cargo run -p minimal --no-default-features --features skia --locked

# 同时编译 Skia CPU 和 OpenGL，本次选择 CPU
cargo run -p widgets --no-default-features --features skia,skia-opengl --locked -- skia --page bindings
```

选择未编译的后端会报错。默认顺序和注入方式见[选择绘制引擎](../docs/guide.md#renderers)。`opengl` 示例的三角形控件始终需要原生 GL 环境，快照导出还会引入 Vello CPU。

`minimal`、`pages`、`widgets`、`rich-editor` 和 `opengl` 启用系统字体。运行 `pages` 时若关闭默认特性，需显式启用 `system-fonts`。中文内容需要中文字体，Linux 构建需要 Fontconfig 开发包（如 `libfontconfig1-dev`）。

`widgets`、`rich-editor` 和 `opengl` 支持 `--smoke-ms <毫秒>` 自动退出：

```sh
cargo run -p widgets --no-default-features --features cpu --locked -- cpu --page bindings --smoke-ms 2000
```

`widgets --page bindings` 同时验证后台保存唤醒 UI，建议使用 2000 毫秒。`minimal` 只接受一个可选的后端名，通过关闭窗口退出。冒烟检查不替代交互和输入法验收。

## 阅读与依赖

- `minimal` 保留单文件应用入口，便于顺序阅读。
- `widgets` 的分类状态与视图位于 `src/pages/`，导航和主题入口位于 `src/app/views.rs`。
- 原 `settings`、`dashboard` 已合并为 `widgets` 的独立页面；`rich-editor` 保留独立文档投影模型。
- 普通应用只直接依赖 `zui`。`custom-widget` 保留最小底层契约依赖，`opengl` 显式增加原生 GL 和快照渲染依赖。

各示例保持独立，不依赖其他示例的启动器。离屏渲染检查和性能基准位于 `tools/`。具体运行、测试命令与能力边界见各目录 README。
