# OpenGL 控件

演示在 ZUI 页面中嵌入原生 OpenGL 三角形，使用按钮控制持续刷新或按需重绘。

```sh
cargo run -p opengl --locked
cargo run -p opengl --no-default-features --features cpu --locked -- cpu --smoke-ms 1600
```

`src/main.rs` 负责页面、动作、窗口及快照入口；`src/triangle.rs` 负责 GL 资源和着色器绘制。点击画面或按左右方向键旋转，按钮可暂停/继续或请求重绘。

即使选择 CPU 合成，也需要原生 OpenGL 环境。此示例面向渲染扩展；入门请先阅读 [minimal](../minimal/README.md)。接口和限制见 [OpenGL 文档](../../docs/guide.md#opengl)。

暂停按钮通过 `ui.field` 读取当前刷新状态并请求切换，重绘按钮发送独立命令。`MessageApplication` 处理控件消息，窗口回调负责缩放和定时退出。

三角形由 `zui-opengl` 在独立上下文中绘制，回读为图片后交给窗口引擎合成。窗口默认启用 Vello GPU 和 CPU，省略参数时使用 Vello GPU。下面的命令让 Skia OpenGL 负责整窗绘制，三角形仍由控件自己的上下文绘制。

```sh
cargo run -p opengl --no-default-features --features skia-opengl --locked -- skia-opengl --smoke-ms 1600
```

快照导出始终通过 `zui-render-vello` 的 `CpuRenderer` 和 `png` 完成，因此选择 Skia 作为窗口引擎时，此示例仍会编译 Vello CPU。

导出快照仍需要可用的原生 GL 环境：

```sh
cargo run -p opengl --no-default-features --features cpu --locked -- cpu --snapshot /tmp/zui-opengl.png
```

自定义绘制和资源释放代码集中在 `triangle.rs`；不要将其中的原生 GL 生命周期代码复制到普通业务控件。
