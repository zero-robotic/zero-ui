# Render 分层与接口冻结计划

> 基线：2026-09-15。本文记录 render crate 重构后的边界，以及冻结公开接口之前仍需完成的工作。

## 1. 目标结构

```text
zui-ui ───────────────────────▶ zui-render-api
                                  ▲
                                  │ scene/paint contract
zui-app ─▶ zui-render facade ─────┼────▶ zui-render-wgpu
             │                    │
             └─ testing（可选）    └────▶ zui-render-opengl (experimental extension)
```

- `zui-render-api`：只放后端无关值类型和 retained scene 协议。不得出现 `wgpu`、`glow`、FBO、Device、Queue、Surface 等原生图形 API 类型。
- `zui-render-wgpu`：当前生产实现，独占 wgpu 对象、GPU cache、pipeline 和 surface；应用不直接依赖。
- `zui-render`：应用唯一入口，拥有 renderer 选择和统一 attach/resize/recover/render/detach 生命周期。内部 `ActiveRenderer` 永不公开，错误统一为后端无关 `RenderError`；录制 renderer 仅在 `test-support` 下通过 `testing` 模块提供。
- `zui-render-opengl`：OpenGL 原生扩展的实验区，提供应用完全控制 GL 命令的 callback 契约；不污染稳定 scene API。
- `zui-render-runtime`：已删除。继续保留会造成两个应用入口、两套错误和生命周期转发，没有独立存在价值。

`zui-render-software-gpu` 已删除：软件 GPU 是 `zui-render-wgpu` 的 adapter 选择与 fallback 策略，不是独立 scene backend，不应复制一套 renderer。`zui-render-cpu` 仍是未接线的未来独立光栅实现占位；在有一致性场景和真实实现前不得扩张其公开 API。

### Facade 公开边界

`zui-render` 根模块采用显式导出白名单，不再通配重导 `zui-render-api`。稳定根只包含 `Renderer`、`RendererOptions` 和 `RenderError`。低层协议按用途分组：

- `resource`：image 等 renderer 资源 ID 和上传数据；
- `surface`：surface metrics、状态和 frame outcome；
- `driver`：供 `zui-app`、一致性测试和自定义集成使用的 scene/paint/driver 协议，不承诺普通应用级稳定性；
- `testing`：仅在 `test-support` feature 下提供 recording renderer 和契约断言。

以下内容不属于稳定根：具体 renderer 类型、实现身份枚举、WGPU/OpenGL 原生对象、`zui-render-api::spi`、retained tree 的 `Arc<Vec<_>>` 存储。`RenderNode` 只通过只读访问器暴露场景内容，通过受控方法完成修改；具体 renderer 如需共享 COW 存储，只能依赖 `zui-render-api::spi`。

## 2. CustomLayer / OpenGL 3D 视图边界

控件树只生成：

```text
PaintCommand::CustomLayer { rect, layer: CustomLayerId, opacity }
```

稳定协议负责 ID、布局区域、物理尺寸、scale、alpha、色彩空间、采样数和按需/连续帧调度。OpenGL 扩展负责 `glow::Context` 与 callback。具体 OpenGL renderer 必须负责：

1. 创建共享 GL context，并确保 callback 执行时 context current；
2. 为每个 layer 创建隔离的 FBO、颜色纹理和可选 depth/stencil/MSAA attachment；
3. callback 前绑定 renderer-owned FBO，callback 后恢复 UI renderer 所需的完整 GL state；
4. 应用可创建 shader、buffer、texture 并自由发出 GL 命令，但不能删除宿主 FBO/attachment、不能绑定窗口 default framebuffer、不能 swap/present；
5. layer 输出 resolve 成普通 UI composition texture，再参与裁剪、opacity、变换与最终 present；
6. 连续地图动画由 `CustomLayerStatus::Continue` 驱动，静态地图使用 invalidate 后按需重画；
7. 大场景优先双缓冲或三缓冲 texture，并用 GL sync 避免 UI 和地图绘制互相阻塞。

当前阶段只冻结后端无关 `CustomLayer` 数据协议和 OpenGL callback 边界。WGPU backend 不具备跨 API texture 互操作时必须返回 `UnsupportedCustomLayer`，不得把该命令当空操作。完整 OpenGL scene backend 通过控件一致性、HiDPI、resize、context loss 和资源销毁测试后，才允许成为 `zui-render` 的可选 backend。

## 3. 冻结前门槛

- [x] `zui-render-api` 与 wgpu 实现分离；
- [x] runtime 编排并入 `zui-render`，删除 `zui-render-runtime`；
- [x] `ActiveRenderer` 和具体 backend 类型不出现在应用 API；
- [x] 根模块使用显式导出白名单，移除具体实现身份查询；
- [x] 稳定根收缩为 `Renderer`、`RendererOptions`、`RenderError`，低层协议进入命名模块；
- [x] headless/recording renderer 隔离到 opt-in `test-support`；
- [x] `RenderNode` 的 COW 和 dirty 存储私有化；
- [x] 初始化与运行错误不暴露 Adapter、Device 等实现术语；
- [x] app 的 surface 恢复只匹配统一错误，不识别 WGPU/OpenGL 错误包装；
- [x] WGPU 不向 facade、app、UI 或 examples 泄漏原生类型；
- [x] CustomLayer 在稳定协议中仅携带数据和 ID；
- [x] OpenGL callback 类型放在独立实验 crate；
- [x] 增加 façade 泄漏回归检查；
- [ ] 在发布前接入完整 API snapshot/semver 检查；
- [ ] 为所有生产 backend 建立同一套 scene、surface、HiDPI 和资源生命周期一致性测试；
- [ ] OpenGL backend 完成长时间 resize、context loss、FBO completeness、GL state 隔离和 3D 压测；
- [ ] 性能指标稳定后冻结 `Renderer` facade；具体 backend crate 和 OpenGL 扩展继续允许迭代。
