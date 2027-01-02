<div align="center">

# ZUI

**用 Rust 构建桌面界面与数据可视化**

声明式视图 · 持久控件状态 · Vello / Skia 渲染 · 可选图表与大屏

[![CI](https://github.com/zero-robotic/zero-ui/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/zero-robotic/zero-ui/actions/workflows/ci.yml)
[![Rust](https://img.shields.io/badge/Rust-1.95%2B-CE422B?logo=rust&logoColor=white)](Cargo.toml)
[![Status](https://img.shields.io/badge/status-active%20development-4B8BBE)](docs/roadmap.md#development)

[快速开始](#quick-start) · [代码示例](#example) · [界面预览](#preview) · [文档](docs/README.md) · [路线图](docs/roadmap.md)

</div>

ZUI 是一个 Rust 自绘 GUI 框架，面向桌面工具、编辑界面与数据可视化。通过统一的 `zui` 依赖接入，使用声明式 View、属性绑定和类型化事件组织界面，按需选择 CPU 或 GPU 渲染。

> **开发中**：API 尚未稳定。采用前请查看[支持范围](#platforms)及[待验收事项](docs/roadmap.md#acceptance)。

<a id="preview"></a>

## 界面预览

<table>
  <tr>
    <th width="50%">深色桌面主题</th>
    <th width="50%">浅色桌面主题</th>
  </tr>
  <tr>
    <td><img src="assets/readme/desktop-dark.png" alt="ZUI 深色主题：设备表单、树形列表、开关、滑块和分段选择" width="100%"></td>
    <td><img src="assets/readme/desktop-light.png" alt="ZUI 浅色主题：同一组设备表单与交互控件" width="100%"></td>
  </tr>
</table>

<details>
<summary><b>查看图表与大屏组件预览</b></summary>

![ZUI 指标卡、趋势图与装饰面板](assets/readme/dashboard.png)

通过 `zui` 的 `charts` / `dashboard` 特性按需启用。实时示例使用模拟数据。

</details>

以上图片由真实控件经 CPU 离屏渲染生成。见[预览资源与复现命令](assets/readme/README.md)。

## 为什么使用 ZUI

- **用 Rust 描述界面**：声明式 View 配合属性绑定和类型化事件，稳定 Key 保留控件状态，后台结果回到 UI 线程处理。
- **按部署需求选择渲染**：Vello 和 Skia 共用布局与绘制命令，可按需编译。Vello 支持保留缓冲和区域重绘，Skia 每帧重绘整个窗口。
- **组合常用桌面界面**：Flex/Grid、滚动与虚拟列表，配合表单、树、可编辑表格、菜单和可拖动排序页签。
- **接入编辑与可视化能力**：纯文本/富文本、撤销重做、IME 桥接和剪贴板；通过 Canvas、自定义 Widget 或可选图表与大屏扩展界面。

ZUI 使用自绘控件统一外观，系统窗口、输入法和剪贴板通过平台适配接入。具体接口与限制见[应用指南](docs/guide.md)。

<a id="quick-start"></a>

## 快速开始

准备 **Rust 1.95+**、Git 和可用桌面会话。GPU 路径需要兼容的图形驱动；中文显示需要系统中文字体。Linux 使用系统字体时还需 Fontconfig 开发包（如 `libfontconfig1-dev`），其他原生依赖取决于所选后端。

```sh
git clone https://github.com/zero-robotic/zero-ui.git
cd zero-ui

# 启动最小计数器，默认使用 Vello GPU。
cargo run -p minimal --locked
```

无需 GPU 时可以单独编译 Vello CPU 或 Skia CPU。

```sh
cargo run -p minimal --no-default-features --features cpu --locked
cargo run -p minimal --no-default-features --features skia --locked
```

要使用 Skia GPU，将上面的 `skia` 换成 `skia-metal`（仅 macOS）或 `skia-opengl`（桌面 OpenGL 3.3 Core）。首次构建需获取 Skia 原生库。引擎初始化失败时会返回错误，不会自动切换到 CPU。详见[选择绘制引擎](docs/guide.md#renderers)。

### 接入现有项目

业务项目只需声明一个 ZUI 依赖。下面使用 CPU、系统字体和原生纯文本剪贴板：

```toml
[dependencies]
zui = { git = "https://github.com/zero-robotic/zero-ui.git", default-features = false, features = ["cpu", "system-fonts", "clipboard"] }
```

默认特性为 `gpu` 和 `system-fonts`；剪贴板、图片解码接口、图表与大屏按需启用。团队使用时固定 Git revision 并提交自己的 `Cargo.lock`。

`zui::desktop::Desktop` 提供默认桌面装配，控件从 `zui::widgets` 导入。完整代码可从仅依赖 `zui` 的 [minimal](examples/minimal/README.md) 开始；特性、字体注册和自定义服务见[依赖与启动](docs/guide.md#entry)。

<a id="example"></a>

## 代码示例

计数器只创建一次控件。按钮更新计数，显示文字自动刷新。

```rust,ignore
use zui::prelude::*;

Desktop::reactive(|ui| {
    let count = ui.state(0_u64);
    let label = ui.display(&count, |n| format!("点击次数：{n}"));
    let increment = ui.button("加一").on_click(move |_| {
        count.set(count.get().saturating_add(1)).unwrap();
    });
    ui.column([label, increment.build()]).padding(24.).gap(16.)
})
.title("ZUI · 最小计数器")
.size(360., 180.)
.run()?;
```

完整启动代码见 [minimal](examples/minimal/README.md)。控件直接连接、共享状态、局部刷新和后台任务见 [应用状态](docs/guide.md#state)。

## 更多示例

在仓库根目录执行：

| 示例 | 命令 | 重点 |
| --- | --- | --- |
| [控件展厅](examples/widgets/README.md) | `cargo run -p widgets --locked -- cpu` | 主题、表单、菜单、树、虚拟表格与页签 |
| [信号与槽](examples/widgets/README.md#信号与槽) | `cargo run -p widgets --locked -- cpu --page signals` | 直接连接、筛选、自动解绑和跨页预览 |
| [状态与绑定](examples/widgets/README.md#状态与绑定) | `cargo run -p widgets --locked -- cpu --page bindings` | 属性绑定、局部刷新与后台任务 |
| [富文本编辑](examples/rich-editor/README.md) | `cargo run -p rich-editor --locked -- cpu` | 富文本编辑与应用自有 Markdown 模型 |
| [图表与监控](examples/widgets/README.md#图表与监控) | `cargo run -p widgets --locked -- cpu --page dashboard` | 指标卡、趋势图与模拟采样 |
| [OpenGL](examples/opengl/README.md) | `cargo run -p opengl --locked -- cpu` | 自定义 shader，仍需要原生 GL 环境 |

上表的 `-- cpu` 在启动时选择 Vello CPU，仍会编译默认启用的 Vello GPU。只编译所需窗口后端的方式见[示例运行约定](examples/README.md#运行约定)。

<details>
<summary><b>没有桌面会话？生成离屏预览</b></summary>

```sh
cargo run -p zui-render-check --no-default-features --features cpu --locked -- cpu artifacts/desktop.png desktop-dark
```

输出 PNG，不需要 GPU 或桌面会话；静态预览不验证窗口交互。

</details>

<a id="platforms"></a>

## 支持范围

| 环境 | 当前状态 |
| --- | --- |
| macOS | 有桌面运行与开发验证记录，完整交互验收仍在推进 |
| Windows / Linux | 桌面后端路径已接入，跨屏 DPI、IME 和平台差异需继续实机验收 |
| 无窗口 CPU 渲染 | 可生成 PNG，用于静态预览和像素回归 |
| 无 GPU 嵌入式 Linux | 需补齐设备显示、输入与性能验收 |
| MCU | 部分库可进行 `no_std + alloc` 编译检查，完整固件与受限后端待实现 |

当前以桌面为主要使用入口。原生系统菜单/文件对话框、完整无障碍和触摸手势等仍在[路线图](docs/roadmap.md#development)中；编译通过或离屏绘制不等于平台交互全部验收。

## 文档

| 用途 | 入口 |
| --- | --- |
| 接入应用、使用状态、布局和控件 | [应用开发指南](docs/guide.md) |
| 查看 10 个框架 crate 的职责、依赖图和绘制流程 | [架构与模块说明](docs/infra.md) |
| 绘制圆弧、渐变、虚线、阴影和模糊效果 | [绘制样式与图层](docs/guide.md#paint-styles) |
| 开发控件、修改运行时、适配渲染与平台 | [内部机制与工程约束](docs/internals.md) |
| 了解未完成能力和待验收范围 | [路线图与验收](docs/roadmap.md) |

按主题查找见[文档索引](docs/README.md)，完整参数与错误类型查源码 rustdoc。

## 参与贡献

提交改动前阅读[模块依赖规则](docs/internals.md#architecture)，并按改动范围执行[检查与专项回归](docs/internals.md#validation)。真实 GPU、原生输入法、跨屏 DPI 和嵌入式设备需分别验证。

通过 [Issues](https://github.com/zero-robotic/zero-ui/issues) 报告问题时，请附操作系统、Rust 版本、渲染后端、启动命令及最小复现；界面问题可附截图或日志。欢迎通过 Pull Request 提交改进。

## 致谢与许可

ZUI 基于 [Vello](https://github.com/linebender/vello)、[Skia](https://skia.org/)、[Parley](https://github.com/linebender/parley)、[Taffy](https://github.com/DioxusLabs/taffy) 和 [winit](https://github.com/rust-windowing/winit) 构建渲染、文字、布局与窗口适配。

工作区声明 `MIT OR Apache-2.0`，见 [Cargo.toml](Cargo.toml)。示例与测试中的 Noto Sans SC 字体使用独立的 SIL Open Font License 1.1，见[字体来源与许可](assets/fonts/README.md)。
