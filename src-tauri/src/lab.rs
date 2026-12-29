//! A persistent, isolated tour with real files. Always created by explicit user action.
use crate::{engine::Engine, guard, model::*};
use anyhow::{ensure, Result};
use std::{fs, io::Write, path::Path};
pub fn init_dirs(root: &Path) -> Result<()> {
    for dir in ["下载", "桌面", "文档", "图片", "音乐", "视频"] {
        fs::create_dir_all(root.join(dir))?;
    }
    Ok(())
}
pub fn example(root: &Path) -> Topic {
    Topic {
        source: root.join("下载"),
        anchor: "线性代数期末模拟试卷".into(),
        exclude: "答案、讲义、题源、解析".into(),
        extensions: "pdf".into(),
        root: root.join("文档"),
        folder: "学习\\线性代数\\期末模拟试卷".into(),
        rename: true,
        enabled: true,
    }
}
pub fn create(root: &Path) -> Result<Engine> {
    if root.join("tour.sqlite3").exists() {
        let existing = Engine::open(&root.join("tour.sqlite3"), Some(root.to_path_buf()))?;
        if existing.active.is_some() {
            return Ok(existing);
        }
    }
    init_dirs(root)?;
    let download = root.join("下载");
    let write = |name: &str, data: &[u8]| -> Result<()> {
        let p = download.join(name);
        if !p.exists() {
            fs::OpenOptions::new()
                .create_new(true)
                .write(true)
                .open(p)?
                .write_all(data)?;
        }
        Ok(())
    };
    let txt = |name: &str| {
        write(
            name,
            format!(
                "{}\n拾序 · Sift 体验区 · 合成样本，仅供本机测试。\n",
                name.trim_end_matches(".txt")
            )
            .as_bytes(),
        )
    };
    for title in [
        "线性代数期末模拟试卷 A卷",
        "线性代数期末模拟试卷 B卷",
        "线性代数期末模拟试卷 C卷",
        "线性代数期末模拟试卷 ABC卷答案",
        "本周项目例会会议纪要",
        "旅行计划与酒店预订",
        "个人简历_校园招聘",
        "软件工程课程设计",
        "毕业论文修改意见",
        "竞赛报名与参赛须知",
        "产品需求文档",
        "项目验收报告",
        "课程讲义_微积分",
        "试题解析_概率论",
        "技术方案评审记录",
        "春季校园招聘资料",
        "电子发票_打车报销",
        "计算机网络课堂笔记",
        "实验报告_大学物理",
        "答辩材料_数学建模",
        "读书笔记与电子书",
        "合作协议归档说明",
        "收款收据_图书报销",
        "行程单与电子车票",
    ] {
        txt(&format!("{}.txt", title))?;
    }
    for (name, bytes) in [
        (
            "课堂板书_01.png",
            include_bytes!("../fixtures/linear.png").as_slice(),
        ),
        (
            "课堂板书_02.png",
            include_bytes!("../fixtures/advanced.png").as_slice(),
        ),
        (
            "归档应用图标.png",
            include_bytes!("../icons/128x128.png").as_slice(),
        ),
        (
            "小尺寸图标.png",
            include_bytes!("../icons/32x32.png").as_slice(),
        ),
    ] {
        write(name, bytes)?;
    }
    for i in 1..=3 {
        let file = download.join(format!("示例工具包_v1.{i}.zip"));
        if !file.exists() {
            let mut archive = zip::ZipWriter::new(
                fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(file)?,
            );
            archive.start_file("README.txt", zip::write::SimpleFileOptions::default())?;
            archive.write_all(format!("Synthetic archive #{i}.").as_bytes())?;
            archive.finish()?;
        }
    }
    for n in [
        "相机原片",
        "毕业设计",
        "待整理的旅行照片",
        "开源工具示例",
        "游戏存档",
    ] {
        fs::create_dir_all(download.join(n))?;
    }
    let project = download.join("开源工具示例");
    if !project.join("Cargo.toml").exists() {
        fs::write(
            project.join("Cargo.toml"),
            "[package]\nname=\"demo\"\nversion=\"0.1.0\"",
        )?;
    }
    let mut demo = Engine::open(&root.join("tour.sqlite3"), Some(root.to_path_buf()))?;
    let mut c = Config::defaults(&demo.places);
    c.read_content = true;
    c.smart_names = true;
    c.grace_secs = 10;
    c.topics.push(example(root));
    for r in &mut c.routes {
        if matches!(r.kind, Kind::Image | Kind::Music | Kind::Video) {
            r.folder = "课程素材".into()
        }
    }
    let trial = demo.trial(c.clone(), 0)?;
    demo.activate(c, &trial.token, &[true; 6])?;
    let plan = demo.scan(0)?;
    let ids: Vec<_> = plan
        .items
        .iter()
        .filter(|i| i.state == State::Ready && i.to.is_some())
        .map(|i| i.id.clone())
        .collect();
    if !ids.is_empty() {
        let report = demo.commit(&ids, false)?;
        if !report.issues.is_empty() {
            demo.notice(report.issues.join(" · "));
        }
    }
    write("005.pdf", include_bytes!("../fixtures/advanced.pdf"))?;
    write("download(1).pdf", include_bytes!("../fixtures/linear.pdf"))?;
    txt("未命名的资料.txt")?;
    demo.tick(now())?;
    demo.tick(now() + 1000)?;
    demo.tick(now() + 6500)?;
    Ok(demo)
}
pub fn inject(app: &mut Engine) -> Result<()> {
    let lab = app
        .lab
        .as_ref()
        .ok_or_else(|| anyhow::anyhow!("只能向体验区投递样本"))?;
    ensure!(!app.paused, "请先恢复整理");
    let p = lab.join("下载");
    let file = p.join("004.pdf.crdownload");
    let dest = p.join("004.pdf");
    guard::verify_root(
        app.active
            .as_ref()
            .ok_or_else(|| anyhow::anyhow!("体验设置不可用"))?,
        &p,
    )?;
    guard::absent(&lab.join("示例已投递"))?;
    guard::absent(&dest)?;
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&file)?;
    f.write_all(include_bytes!("../fixtures/linear.pdf"))?;
    f.sync_all()?;
    drop(f);
    let s = guard::stamp(&file)?;
    guard::Moving::lock(&file, &s, false)?.rename(&dest)?;
    let _ = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(lab.join("示例已投递"))?;
    app.revision += 1;
    Ok(())
}
