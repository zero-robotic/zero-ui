# 最小计数器

一个窗口、一段文字、一个按钮。完整应用代码位于 `src/main.rs`，没有剪贴板、定时任务或展厅功能依赖。

```sh
cargo run -p minimal --locked
cargo run -p minimal --no-default-features --features cpu --locked -- cpu
```

默认使用 Vello GPU。点击“加一”更新计数；Tab 聚焦按钮，Space/Enter 激活，点击窗口关闭按钮退出。

1. `Desktop::reactive` 构建窗口，`ui.state(0)` 创建计数属性。
2. `ui.display(&count, ...)` 观察这个属性，`ui.button("加一").on_click(...)` 在点击时读取最新值并加一。
3. `ui.column` 组合文字和按钮。计数变化只刷新显示文字。

下一步可运行[信号与槽](../widgets/README.md#信号与槽)，尝试在控件间直接传值。

更多控件及共享状态的接入方式见 [应用状态与绑定](../../docs/guide.md#state)。

应用入口只依赖 `zui`。系统字体由 `zui/system-fonts` 可选能力提供；没有中文字体的系统需先安装中文字体。复制到独立项目时按[统一应用入口](../../docs/guide.md#entry)配置单个依赖。只启用一个窗口后端时可以省略运行参数。切换到 Skia 或编译多个后端见[示例运行约定](../README.md#运行约定)。

下列测试无需窗口。启用 `skia` 时还会检查计数器场景的离屏像素。

```sh
cargo test -p minimal --no-default-features --features cpu --locked
cargo test -p minimal --no-default-features --features skia --locked
```
