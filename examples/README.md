# 示例导航

每个目录是独立 Cargo 包，从仓库根目录运行。建议从 `minimal` 开始，再按学习目标选择。

| 分类 | 示例 | 学习目标 | 启动方式 |
| --- | --- | --- | --- |
| 入门 | [minimal](minimal/README.md) | 窗口、状态、事件与视图 | `cargo run -p minimal --locked` |
| 控件查询 | [widgets](widgets/README.md) | 控件、状态绑定、后台任务和图表监控 | `cargo run -p widgets --locked` |
| 完整应用 | [rich-editor](rich-editor/README.md) | 编辑事务、文档版本与 Markdown 投影 | `cargo run -p rich-editor --locked` |
| 扩展集成 | [custom-widget](custom-widget/README.md) | 自定义仪表与滑块共享一个字段 | `cargo run -p custom-widget --example linked --locked` |
| 扩展集成 | [opengl](opengl/README.md) | 原生 GL 内容与资源生命周期 | `cargo run -p opengl --locked` |

## 运行约定

`minimal` 默认只构建 GPU，`custom-widget --example linked` 使用 CPU。`widgets`、`rich-editor` 和 `opengl` 默认构建 CPU/GPU，运行时省略后端参数使用 GPU。所有窗口示例都支持仅构建并运行 CPU 后端：

```sh
cargo run -p widgets --no-default-features --features cpu --locked -- cpu
```

同一命令也适用于 `minimal`、`rich-editor` 和 `opengl`。OpenGL 即使使用 CPU 合成也需要原生 GL 环境。桌面会话需要已安装字体；系统字体按需加载，不嵌入仓库字体。中文内容需要中文字体；Linux 构建需要 Fontconfig 开发包（如 `libfontconfig1-dev`）。

`widgets`、`rich-editor` 和 `opengl` 支持 `--smoke-ms <毫秒>` 自动退出：

```sh
cargo run -p widgets --no-default-features --features cpu --locked -- cpu --page bindings --smoke-ms 2000
```

`widgets --page bindings` 同时验证后台保存唤醒 UI，建议使用 2000 毫秒。`minimal` 只接受可选的 `cpu` / `gpu`，通过关闭窗口退出。冒烟检查不替代交互和输入法验收。

## 阅读与依赖

- `minimal` 保留单文件应用入口，便于顺序阅读。
- `widgets` 的分类状态与视图位于 `src/pages/`，导航和主题入口位于 `src/app/views.rs`。
- 原 `settings`、`dashboard` 已合并为 `widgets` 的独立页面；`rich-editor` 保留独立文档投影模型。
- 普通应用只直接依赖 `zui`。`custom-widget` 保留最小底层契约依赖，`opengl` 显式增加原生 GL 和快照渲染依赖。

各示例保持独立，不依赖其他示例的启动器。离屏渲染检查和性能基准位于 `tools/`。具体运行、测试命令与能力边界见各目录 README。
