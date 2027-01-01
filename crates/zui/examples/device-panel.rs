//! Run with cargo run -p zui --example device-panel
use zui::{
    app::reactive::Region,
    desktop::Panel,
    prelude::*,
    ui::ReactiveUi,
    widgets::{Date, TableColumn, TableColumnId, TableRow, TableRowId, Time},
};

fn panel(ui: &ReactiveUi<'_, Panel>) -> Region {
    let group = ui.state(1_u64);
    let advanced = ui.state(false);
    let devices = ui.state(vec![
        TableRow::new(TableRowId(10), vec!["温度探头".into(), "20".into()]),
        TableRow::new(TableRowId(20), vec!["湿度探头".into(), "50".into()]),
    ]);
    let status = ui.state("按 Enter 提交阈值".to_owned());
    let notice = status.clone();
    let check = ui.tasks().command(
        |rows: Vec<TableRow>| {
            rows.iter()
                .map(|r| r.cells[1].parse::<u32>())
                .sum::<Result<u32, _>>()
        },
        move |_, result| {
            let text = match result {
                Ok(total) => format!("阈值合计 {total}"),
                Err(_) => "阈值校验失败".to_owned(),
            };
            let _ = notice.set(text);
        },
    );
    let running = check.clone();
    let reset_group = group.clone();
    let reset_advanced = advanced.clone();
    let grid = ui
        .table(
            &devices,
            [
                TableColumn::new(TableColumnId(1), "设备", 240.),
                TableColumn::new(TableColumnId(2), "阈值", 200.),
            ],
        )
        .editable(TableColumnId(2))
        .validate(|_, value| {
            if value.parse::<u32>().is_ok_and(|n| n <= 100) {
                Ok(())
            } else {
                Err("请输入 0 到 100 的整数".into())
            }
        })
        .build()
        .height(180.);
    let output = ui.display(&status, |s| s);
    ui.column([
        ui.heading("设备配置"),
        ui.row([
            ui.combo_box(&[(1, "实验室"), (2, "仓库")])
                .bind(&group)
                .build()
                .flex(1.),
            ui.checkbox("定时采集").bind(&advanced).build(),
            ui.button("重置选项")
                .on_click(move |_| {
                    batch(|tx| {
                        tx.set(&reset_group, 1);
                        tx.set(&reset_advanced, false);
                    })
                    .unwrap();
                })
                .build(),
        ])
        .align_center()
        .gap(12.),
        ui.display(&group, |id| format!("当前数据组 {id}")),
        ui.when(&advanced, |ui| {
            ui.row([
                ui.date_picker(Date::new(2027, 1, 1).unwrap()).build(),
                ui.time_picker(Time::new(9, 0, 0).unwrap()).build(),
            ])
            .gap(12.)
        }),
        grid,
        ui.row([
            ui.disabled_when(move || running.is_running())
                .button("计算合计")
                .on_click(move |_| {
                    if let Err(error) = check.run(devices.get()) {
                        let _ = status.set(error.to_string());
                    }
                })
                .build(),
            output,
        ])
        .gap(12.)
        .align_center(),
    ])
    .gap(12.)
    .padding(20.)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    Desktop::reactive(panel)
        .title("设备配置")
        .size(540., 480.)
        .run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zui::{app::Application, platform::WindowMetrics, types::Extent};
    #[test]
    fn panel_mounts_and_lays_out() {
        let mut host = Desktop::reactive(panel)
            .font(std::sync::Arc::from(
                include_bytes!("../../../assets/fonts/NotoSansSC.ttf").as_slice(),
            ))
            .unwrap()
            .host()
            .unwrap();
        host.animate(
            WindowMetrics {
                extent: Extent::new(540, 480),
                scale: 1.,
                occluded: false,
            },
            std::time::Duration::ZERO,
        )
        .unwrap();
    }
}
