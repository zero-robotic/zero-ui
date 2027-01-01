# 开发工具

以下命令从仓库根目录运行。

- `python3 tools/check-dependencies.py`：检查内部依赖边及功能隔离；需要本地 Cargo 依赖缓存。
- `python3 tools/check-mcu.py --target thumbv7em-none-eabihf`：编译裸机目标上的可移植库；需要预先安装对应 Rust target。
- `render-check` 提供 Vello 离屏预览和渲染回归测试。
- `window-check` 支持 Vello 和 Skia 窗口检查，刷新性能基准使用 Vello。

## 持久渲染树基准

```sh
cargo run --locked --release -p zui-render-check --no-default-features --features cpu --example retained-tree -- 31
```

同一棵树的实现分别使用完整提交和允许局部提交两种模式，两者都使用 Vello 保留式 CPU 渲染器。完整提交仍允许后端比较命令差异。每种场景交替运行四轮，每轮预热后采样 31 帧。CSV 报告更新及场景生成、到像素输出的耗时和提交命令数，不含窗口呈现。计时外逐帧与禁用缓存的完整重绘对比，图表描边允许每通道差 1，其他场景要求完全一致。

## 窗口检查与控件演示

默认窗口用径向渐变背景、虚线参考线和带阴影的渐变柱状图检查图层混合与高斯模糊。单击或按空格切换配色。

`zui-window-check` 默认编译 Vello GPU 和 CPU。第一个位置参数选择已编译的后端，`--tabs` 和 `--images` 分别检查标签页状态恢复和异步图片加载，两者互斥。`--smoke-ms` 设置自动退出时间。

```sh
cargo run -p zui-window-check --locked -- cpu
cargo run -p zui-window-check --locked -- cpu --tabs
cargo run -p zui-window-check --locked -- cpu --images
cargo run -p zui-window-check --locked --no-default-features --features skia -- --tabs --smoke-ms 1600
cargo run -p zui-window-check --locked --no-default-features --features skia-opengl -- --smoke-ms 1600
# 仅 macOS
cargo run -p zui-window-check --locked --no-default-features --features skia-metal -- --smoke-ms 1600
```

控件和监控演示见 [widgets](../examples/widgets/README.md)。检查整窗绘制与嵌入 GL 控件共存时，使用 [opengl 示例](../examples/opengl/README.md)。

## 离屏渲染回归

`zui-render-check` 的预览命令按顺序接收后端名、输出路径和场景名。后端只接受 `cpu` 或 `gpu`，省略时默认选择 `gpu`。仅编译 CPU 时仍需显式传入 `cpu`。可用场景见[预览入口](render-check/src/main.rs)。

```sh
cargo run -p zui-render-check --no-default-features --features cpu --locked -- cpu artifacts/desktop.png desktop-dark
cargo test -p zui-render-check --no-default-features --features cpu --locked --test popups_and_inputs --test data_views
```

Skia CPU 的裁剪、变换、字形和预乘透明度回归由适配器自身覆盖。最小应用另有启用 `skia` 后运行的场景像素检查。

```sh
cargo test -p zui-render-skia --locked
cargo test -p minimal --no-default-features --features skia --locked
```

[绘制效果测试](render-check/tests/effects.rs) 用同一场景检查关键像素和错误分类。启用 `skia` 后，还会在 1、1.25、1.5、1.75、2 倍缩放下，对照 Skia CPU 比较完整画面。每通道平均绝对误差上限为 3，差值超过 32 的通道样本最多占 2%。Vello 局部重绘与同后端全帧结果要求逐像素一致。

```sh
cargo test -p zui-render-check --no-default-features --features cpu,skia --locked --test effects
cargo test -p zui-render-check --features skia --locked --test effects -- --include-ignored
```

Skia 原生 GPU 检查在主线程创建窗口，通过同一上下文绘制到离屏纹理并回读。需要桌面环境，Metal 仅限 macOS。窗口交换和实际显示仍用上面的窗口检查工具验证。

```sh
cargo run -p zui-render-check --no-default-features --features skia-window --locked --example skia-pixels -- metal
cargo run -p zui-render-check --no-default-features --features skia-window --locked --example skia-pixels -- opengl
```

## 比较刷新性能

将 `window-check` 的 `refresh-bench` 输出保存为 CSV，然后比较相同工作负载的多轮结果：

```sh
python3 tools/compare-refresh.py --before before-1.csv before-2.csv --after after-1.csv after-2.csv
```

前后轮数、场景集合以及每个场景的 samples 和 checksum 必须一致。
CSV 必须包含 `scenario,samples,checksum,p50_us,p95_us,update_us,draw_us`；允许额外列。
脚本拒绝重复场景、缺失数据、无效采样数以及负数或非有限耗时。
校验失败时返回退出码 2，并显示文件或比较项相关的错误信息。

报告使用各轮 P50/P95 的中位数，以及各轮 update + draw 的中位数。
“耗时降低”出现负值表示变慢；基准耗时为零时显示 `N/A`。
此脚本适用于 CPU `refresh-bench` CSV，不适用于列结构不同的 `gpu-refresh-bench`。

运行 Python 工具回归测试：

```sh
python3 -B -m unittest discover -s tools/tests -v
```

## 共享实现

两个 Rust 工具保持独立，共享各自内部的重复实现：

- `window-check/examples/support/mod.rs`：CPU/GPU 基准共用的场景模型、输入事件和分位数统计；计时与渲染流程仍在各自入口中。
- `render-check/tests/support/mod.rs`：交互测试共用的字体、布局和键盘事件辅助函数。
- `render-check/src/preview_support.rs`：预览共用的内置字体初始化；控件布局及交互步骤由各场景管理。
- `check-dependencies.py` 的 `selected_dependencies`：集中执行和解析 Cargo 依赖树，检查规则保留在调用处。
