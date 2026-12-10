mod core;
mod menu;
mod palette;

use anyhow::Result;
use clap::{Parser, Subcommand};
use core::Paths;

#[derive(Parser)]
#[command(name = "w11cursor", version, about = "Win11 概念版光标工具（Rust）")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// 运行菜单栏 App
    Menu,
    /// 应用颜色：slug / white / dark / pink / pink-dark / off
    Apply { color: String },
    /// 自动轮换
    Rotate {
        #[command(subcommand)]
        action: RotateAction,
    },
    /// 从 cape 重新生成 48 色光标预览
    Previews,
    /// 从基础 cape 重新生成 48 色（96 个明暗 cape）并写 palette.json
    Palette,
    /// 查看当前轮换状态
    Status,
}

#[derive(Subcommand)]
enum RotateAction {
    Start,
    Stop,
    Status,
    Next,
    Run,
    Resume,
    Goto { index: usize },
    List,
    Interval { seconds: i64 },
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    let paths = Paths::new();
    core::warm_cursor_target_cache();

    match cli.command {
        Commands::Menu => menu::run(paths),
        Commands::Apply { color } => core::apply_named(&paths, &color),
        Commands::Previews => {
            core::generate_previews(&paths)?;
            Ok(())
        }
        Commands::Palette => palette::build(&paths),
        Commands::Status => core::rotate_status(&paths),
        Commands::Rotate { action } => match action {
            RotateAction::Start => core::rotate_start(&paths),
            RotateAction::Stop => core::rotate_stop(&paths),
            RotateAction::Status => core::rotate_status(&paths),
            RotateAction::Next | RotateAction::Run => {
                let index = core::rotate_next(&paths)?;
                let palette = core::load_palette(&paths)?;
                if let Some(entry) = palette.get(index) {
                    println!("已切换: {} ({})", entry.name, entry.hex);
                }
                Ok(())
            }
            RotateAction::Resume => {
                let index = core::rotate_resume(&paths)?;
                let palette = core::load_palette(&paths)?;
                if let Some(entry) = palette.get(index) {
                    println!("已恢复上次颜色: {} ({})", entry.name, entry.hex);
                }
                Ok(())
            }
            RotateAction::Goto { index } => {
                core::apply_index(&paths, index)?;
                Ok(())
            }
            RotateAction::List => {
                for (index, entry) in core::load_palette(&paths)?.iter().enumerate() {
                    println!("{:2}. {}\t{}", index + 1, entry.name, entry.hex);
                }
                Ok(())
            }
            RotateAction::Interval { seconds } => core::rotate_interval(&paths, seconds),
        },
    }
}
