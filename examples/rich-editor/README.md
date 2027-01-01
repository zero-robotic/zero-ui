# 富文本编辑与 Markdown 投影

展示应用持有文档、控件提交编辑请求、应用确认版本的完整流程，下方同步显示应用保存的 Markdown。

```sh
cargo run -p rich-editor --locked
cargo run -p rich-editor --no-default-features --features cpu --locked -- cpu
```

默认构建 Vello CPU 和 GPU，省略参数时使用 Vello GPU。切换到 Skia 见[示例运行约定](../README.md#运行约定)。

点击编辑区开始输入，Cmd/Ctrl+B、I 为选区添加粗体或斜体，Cmd/Ctrl+Z 撤销。可在中文组合输入期间缩放、滚动，检查候选框位置和版本确认。关闭窗口退出；`--smoke-ms 1600` 用于自动启动并退出，不替代真实输入法验收。

## 阅读入口

- `src/main.rs`：参数、系统字体、初始文档与 `Desktop` 启动。
- `src/app.rs`：编辑视图、事件处理、版本确认与窗口生命周期。
- `src/lib.rs`：独立的 `MarkdownModel`，负责解析、序列化、位置映射和编辑事务。
- `tests/projection.rs`：应用侧事务重放、过期请求、组合输入确认、撤销重做、跨段落粘贴与格式化。

编辑器通过 `ui.control(...).on(Clone::clone)` 将类型化的编辑、状态和拒绝事件交给应用。

应用在自己的快照上重放每个 `EditRequest`，验证后确认对应版本；正常编辑不改变 `session`。控件持有交互状态，应用持有存储与 Markdown 规则。本示例只直接依赖 `zui`，启用系统字体和剪贴板。

## 能力边界

`MarkdownModel` 只演示非嵌套粗体、斜体和行内代码，不是完整 CommonMark 解析器。导入会规范化源文本，无法保留原始标记写法；部分富文本属性组合可以保留在快照中，但无法完整序列化到本示例的 Markdown。正式应用应替换为自己的 AST、解析器与序列化策略。

```sh
cargo test -p rich-editor --no-default-features --features cpu --locked
```
