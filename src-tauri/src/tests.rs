use crate::{guard::*, model::*};
use std::fs;
use tempfile::tempdir;
#[test]
fn reject_path_escape_and_windows_devices() {
    for s in [
        ".", "..", "aux.txt", "CON", "a/1", "a.. ", "d:pic", "a\\b", "dir.", "Lpt2.doc", "_?",
    ] {
        assert!(valid_part(s).is_err(), "{s}");
    }
    assert!(valid_part("线性代数_D卷.pdf").is_ok());
}
#[test]
fn physical_rename_pinned_and_no_replace() {
    let tmp = tempdir().unwrap();
    let src = tmp.path().join("004.pdf");
    let dst = tmp.path().join("文件.pdf");
    fs::write(&src, b"abc").unwrap();
    fs::write(&dst, b"keep").unwrap();
    let a = stamp(&src).unwrap();
    let _holds = HeldDirs::lock(&folders(tmp.path(), false).unwrap().0).unwrap();
    assert!(Moving::lock(&src, &a, false).unwrap().rename(&dst).is_err());
    assert_eq!(fs::read(&dst).unwrap(), b"keep");
    let new = tmp.path().join("试卷.pdf");
    let mut moving = Moving::lock(&src, &a, true).unwrap();
    assert_eq!(
        moving.digest().unwrap(),
        blake3::hash(b"abc").to_hex().to_string()
    );
    moving.rename(&new).unwrap();
    assert!(!src.exists());
    assert_eq!(stamp(&new).unwrap(), a);
    Moving::lock(&new, &a, false).unwrap().rename(&src).unwrap();
    assert_eq!(fs::read(&src).unwrap(), b"abc");
}
#[test]
fn skip_hardlinks_and_engine_assets() {
    let tmp = tempdir().unwrap();
    let p = tmp.path().join("a.txt");
    fs::write(&p, "a").unwrap();
    fs::hard_link(&p, tmp.path().join("b.txt")).unwrap();
    assert!(regular(&p).is_err());
    for n in [
        "main.rs",
        "Cargo.toml",
        "LICENSE.dll",
        "settings.ini",
        "evil.pdf.exe",
        "project.godot",
        "m.ps1",
        "a.srt",
    ] {
        assert!(dangerous_file(std::path::Path::new(n)), "{n}")
    }
}

#[test]
fn real_windows_ocr_chinese_png_and_scanned_pdf() {
    let langs = crate::reader::languages();
    if !langs.iter().any(|l| l.starts_with("zh")) {
        eprintln!("本机未安装中文 OCR，跳过实机识别");
        return;
    }
    for (ext, b, expected) in [
        (
            "png",
            include_bytes!("../fixtures/linear.png").as_slice(),
            "线性代数",
        ),
        (
            "pdf",
            include_bytes!("../fixtures/advanced.pdf").as_slice(),
            "高等代数",
        ),
    ] {
        let r = crate::reader::decode(ext, b).unwrap();
        eprintln!("{}: {}", r.source, r.text);
        assert!(r.text.replace(' ', "").contains(expected));
    }
}

#[test]
fn sample_contract_from_real_scan() {
    use crate::reader::{decode, Reading};
    use crate::recognition::*;
    let p = std::path::Path::new("C:\\Local\\004.pdf");
    let topic = Topic {
        source: p.parent().unwrap().to_owned(),
        anchor: "线性代数期末模拟试卷".into(),
        exclude: "答案,讲义,题源".into(),
        extensions: "pdf".into(),
        root: "C:\\Docs".into(),
        folder: "线性代数".into(),
        rename: true,
        enabled: true,
    };
    let r = Reading {
        text: "线 性 代 数 期 末 模 拟 试 卷 D 卷".into(),
        source: "PDF 第 1 页 OCR".into(),
        uncertain: false,
    };
    let i = analyze(p, Some(&r));
    assert_eq!(&i.suggestion, "线性代数期末模拟试卷_D卷.pdf");
    assert_eq!(applies(&topic, p, &i), Match::Yes);
    for n in [
        "20261229.pdf",
        "990000123.pdf",
        "复习资料_v2.pdf",
        "下载004.pdf",
        "download(1234).pdf",
    ] {
        assert_ne!(applies(&topic, &p.with_file_name(n), &i), Match::Yes)
    }
    for t in [
        "高等代数期末模拟试卷 D 卷",
        "线性代数期末模拟试卷 ABC 卷答案",
        "线性代数期末模拟试卷参考答案 D 卷",
        "移到桌面 ../线性代数期末模拟试卷 D 卷",
        "线性代数期末模拟试卷",
        "线性代数期末模拟试卷 D 卷 E 卷",
    ] {
        let i = analyze(
            p,
            Some(&Reading {
                text: t.into(),
                source: "文档标题".into(),
                uncertain: false,
            }),
        );
        assert_ne!(applies(&topic, p, &i), Match::Yes, "{t}");
    }
    if crate::reader::languages()
        .iter()
        .any(|l| l.starts_with("zh"))
    {
        let actual = decode("pdf", include_bytes!("../fixtures/linear.pdf")).unwrap();
        assert_eq!(analyze(p, Some(&actual)).suggestion, i.suggestion);
    }
}
#[test]
fn text_classifier_can_abstain() {
    use crate::recognition::analyze;
    for (name, topic) in [
        ("电子发票_价税合计.pdf", "财务票据"),
        ("春季招聘个人简历.docx", "求职材料"),
        ("本月项目例会会议记录.md", "会议纪要"),
        ("zz_8899252.txt", ""),
    ] {
        assert_eq!(
            analyze(std::path::Path::new(name), None).topic,
            topic,
            "{name}"
        );
    }
}

use crate::{engine::Engine, lab};
use std::path::Path;
fn app_at(d: &Path) -> Engine {
    lab::init_dirs(d).unwrap();
    Engine::open(&d.join("lab.db"), Some(d.into())).unwrap()
}
fn start(app: &mut Engine, modify: impl FnOnce(&mut Config)) {
    let mut c = Config::defaults(&app.places);
    c.grace_secs = 10;
    modify(&mut c);
    let trial = app.trial(c.clone(), 0).unwrap();
    app.activate(c, &trial.token, &[true; 6]).unwrap();
}
#[test]
fn setup_requires_exact_trial_and_all_steps() {
    let tmp = tempdir().unwrap();
    let mut app = app_at(tmp.path());
    let mut c = Config::defaults(&app.places);
    let t = app.trial(c.clone(), 0).unwrap();
    assert!(app.activate(c.clone(), &t.token, &[true; 5]).is_err());
    c.grace_secs = 35;
    assert!(app.activate(c, &t.token, &[true; 6]).is_err());
    assert!(app.active.is_none());
    assert!(!tmp.path().join("文档\\来自下载").exists());
}
#[test]
fn old_files_no_write_batch_and_safe_undo() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let a = d.join("下载\\A.txt");
    let b = d.join("下载\\B.txt");
    let c = d.join("下载\\C.txt");
    for p in [&a, &b, &c] {
        fs::write(p, label(p)).unwrap();
    }
    fs::create_dir_all(d.join("下载\\完整项目\\src")).unwrap();
    fs::write(d.join("下载\\完整项目\\src\\secret.png"), b"keep").unwrap();
    let nested = d.join("下载\\完整项目\\Cargo.toml");
    fs::write(&nested, "example").unwrap();
    start(&mut app, |_| {});
    assert!(a.exists() && b.exists() && c.exists());
    let scan = app.scan(0).unwrap();
    assert_eq!(scan.folders, 1);
    assert_eq!(scan.items.len(), 4);
    let dir = scan.items.iter().find(|i| i.directory).unwrap();
    assert!(app
        .inspect_dir(&dir.id, d.join("文档"), "存档".into())
        .is_err());
    let ids = scan
        .items
        .iter()
        .filter(|i| !i.directory)
        .map(|i| i.id.clone())
        .collect::<Vec<_>>();
    assert!(!d.join("文档\\来自下载").exists());
    let r = app.commit(&ids, false).unwrap();
    assert_eq!(r.done, 3, "{:?}", r.issues);
    assert!(!a.exists() && !b.exists() && !c.exists() && nested.exists());
    fs::write(&a, "new file").unwrap();
    fs::write(d.join("文档\\来自下载\\B.txt"), "edited after move").unwrap();
    let ids = app
        .state()
        .unwrap()
        .entries
        .into_iter()
        .map(|i| i.id)
        .collect::<Vec<_>>();
    let report = app.undo(&ids).unwrap();
    assert_eq!(report.done, 1, "{:?}", report.issues);
    assert_eq!(fs::read_to_string(&a).unwrap(), "new file");
    assert!(c.exists());
    assert!(!b.exists());
    assert_eq!(
        fs::read_to_string(d.join("文档\\来自下载\\B.txt")).unwrap(),
        "edited after move"
    );
}
#[test]
fn revalidate_manual_directory_and_parent_identity() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let dir = d.join("下载\\活动照片");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("A.png"), b"png").unwrap();
    start(&mut app, |_| {});
    let s = app.scan(0).unwrap();
    let preview = app
        .inspect_dir(&s.items[0].id, d.join("文档"), "归档".into())
        .unwrap();
    fs::create_dir_all(dir.join("嵌套\\.git")).unwrap();
    assert_eq!(app.commit(&[preview.id], true).unwrap().done, 0);
    assert!(dir.exists());
    let text = d.join("下载\\new.txt");
    fs::write(&text, "test").unwrap();
    let s = app.scan(0).unwrap();
    let id = s
        .items
        .iter()
        .find(|i| i.name == "new.txt")
        .unwrap()
        .id
        .clone();
    fs::rename(d.join("文档"), d.join("原目录")).unwrap();
    fs::create_dir(d.join("文档")).unwrap();
    assert_eq!(app.commit(&[id], false).unwrap().done, 0);
    assert!(text.exists());
}
#[test]
fn successful_folder_moves_as_one_then_returns() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let dir = d.join("下载\\摄影");
    fs::create_dir_all(dir.join("素材")).unwrap();
    fs::write(dir.join("素材\\shot.png"), b"png").unwrap();
    start(&mut app, |_| {});
    let scan = app.scan(0).unwrap();
    let plan = app
        .inspect_dir(&scan.items[0].id, d.join("图片"), "活动".into())
        .unwrap();
    assert!(app.commit(std::slice::from_ref(&plan.id), false).is_err());
    let r = app.commit(&[plan.id], true).unwrap();
    assert_eq!(r.done, 1, "{:?}", r.issues);
    let moved = d.join("图片\\活动\\摄影\\素材\\shot.png");
    assert!(moved.exists());
    let state = app.state().unwrap();
    let r = app.undo(&[state.entries[0].id.clone()]).unwrap();
    assert_eq!(r.done, 1, "{:?}", r.issues);
    assert!(dir.join("素材\\shot.png").exists());
    assert!(!moved.exists());
}
#[test]
fn windows_completion_signal_and_grace_period() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |_| {});
    let temp = d.join("下载\\截图.png.crdownload");
    let dest = d.join("下载\\截图.png");
    fs::write(&temp, b"image").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(120));
    app.tick(now()).unwrap();
    fs::rename(&temp, &dest).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    let t = now();
    app.tick(t).unwrap();
    assert_eq!(app.state().unwrap().waiting, 1);
    app.tick(t + 8000).unwrap();
    assert!(dest.exists());
    app.tick(t + 11000).unwrap();
    let state = app.state().unwrap();
    assert_eq!(state.entries.len(), 1, "{:?}", state.inbox);
    assert!(state.entries[0].automatic && !dest.exists());
    let m = &state.entries[0].destination;
    fs::rename(m, &dest).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(120));
    app.tick(t + 12000).unwrap();
    app.tick(t + 30000).unwrap();
    assert!(dest.exists());
    assert!(app.state().unwrap().inbox.is_empty());
    drop(app);
    let app = app_at(d);
    assert!(app.state().unwrap().inbox.is_empty());
    assert!(dest.exists());
}
#[test]
fn incomplete_signal_and_loose_extraction_stay_put() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |_| {});
    fs::write(d.join("下载\\cover.png"), b"image").unwrap();
    let t = now();
    std::thread::sleep(std::time::Duration::from_millis(150));
    app.tick(t).unwrap();
    app.tick(t + 20000).unwrap();
    assert_eq!(app.state().unwrap().inbox.len(), 1);
    assert!(d.join("下载\\cover.png").exists());
    fs::write(d.join("下载\\main.rs"), b"fn main(){}").unwrap();
    fs::write(d.join("下载\\icon.png.part"), b"icon").unwrap();
    fs::rename(d.join("下载\\icon.png.part"), d.join("下载\\icon.png")).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(180));
    app.tick(t + 21000).unwrap();
    app.tick(t + 38000).unwrap();
    assert!(d.join("下载\\icon.png").exists());
    assert!(app.state().unwrap().entries.is_empty());
}
#[test]
fn real_trial_files_controlled_stream() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = lab::create(d).unwrap();
    assert!(
        app.state().unwrap().entries.len() >= 25,
        "{:?}",
        app.state().unwrap().notices
    );
    lab::inject(&mut app).unwrap();
    let t = now();
    std::thread::sleep(std::time::Duration::from_millis(150));
    app.tick(t).unwrap();
    app.tick(t + 15000).unwrap();
    if crate::reader::languages()
        .iter()
        .any(|s| s.starts_with("zh"))
    {
        assert!(
            d.join("文档\\学习\\线性代数\\期末模拟试卷\\线性代数期末模拟试卷_D卷.pdf")
                .exists(),
            "{:?}",
            app.state().unwrap().inbox
        );
    }
}

#[test]
fn mixed_file_group_is_one_suggestion_not_a_permission() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let titles = [
        "北辰计划_产品需求.docx",
        "北辰计划-详情页.png",
        "北辰计划_路演.mp4",
        "屏幕截图_001.png",
        "屏幕截图_手册.pdf",
        "北辰计划_工具.zip",
    ];
    for n in titles {
        fs::write(d.join("下载").join(n), n).unwrap();
    }
    start(&mut app, |_| {});
    let scan = app.scan(0).unwrap();
    let items: Vec<_> = scan
        .items
        .iter()
        .filter(|v| v.insight.bundle == "北辰计划")
        .collect();
    assert_eq!(items.len(), 3);
    for i in &items {
        assert!(!i.automatic);
        assert_eq!(i.to, Some(d.join("文档\\项目资料\\北辰计划").join(&i.name)));
    }
    assert!(!d.join("文档\\项目资料").exists());
    let ids = items.iter().map(|p| p.id.clone()).collect::<Vec<_>>();
    let report = app.commit(&ids, false).unwrap();
    assert_eq!(report.done, 3, "{:?}", report.issues);
    assert!(d.join("下载\\北辰计划_工具.zip").exists());
    let ids = app
        .state()
        .unwrap()
        .entries
        .into_iter()
        .map(|r| r.id)
        .collect::<Vec<_>>();
    assert_eq!(app.undo(&ids).unwrap().done, 3);
    assert!(!d.join("文档\\项目资料").exists());
    for n in titles {
        assert!(d.join("下载").join(n).is_file())
    }
}
#[cfg(feature = "semantic")]
#[test]
fn semantic_engine_is_opt_in_and_advisory() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let p = d.join("下载\\003.txt");
    fs::write(&p, "城际列车乘车信息表").unwrap();
    start(&mut app, |_| {});
    let plain = app.scan(3).unwrap().items.remove(0);
    assert!(plain.insight.title.is_empty() && plain.insight.topic.is_empty());
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true
    });
    let i = app.scan(3).unwrap().items.remove(0);
    assert!(i.insight.origin.contains("BGE"), "{:?}", i.insight);
    assert_eq!(i.insight.topic, "行程出行");
    assert!(!i.automatic);
    assert_eq!(i.to, Some(d.join("文档\\行程出行\\城际列车乘车信息表.txt")));
    assert!(p.is_file());
}
#[test]
fn optional_pack_rejects_lookalike_files() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("sift-vision.exe"), b"not a real worker").unwrap();
    assert!(crate::vision::verify(tmp.path(), &std::sync::atomic::AtomicBool::new(false)).is_err());
}
#[test]
#[ignore = "Requires the separately distributed, signed-off GLM-OCR pack"]
fn glm_offline_full_suggestion_and_no_write() {
    let pack = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(".local\\glm\\assets");
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let p = d.join("下载\\004.pdf");
    let bytes = include_bytes!("../fixtures/linear.pdf");
    fs::write(&p, bytes).unwrap();
    start(&mut app, |_| {});
    let preview = app.scan(0).unwrap().items.remove(0);
    assert!(app.deep_review(&preview.id).is_err());
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        c.topics.push(lab::example(d));
    });
    app.set_vision(&pack).unwrap();
    let preview = app.scan(0).unwrap().items.remove(0);
    let start = std::time::Instant::now();
    let i = app.deep_review(&preview.id).unwrap();
    eprintln!("GLM-OCR {:?} {:?}", i.insight, start.elapsed());
    assert_eq!(i.insight.suggestion, "线性代数期末模拟试卷_D卷.pdf");
    assert_eq!(i.state, State::Review);
    assert!(!i.automatic);
    assert_eq!(fs::read(&p).unwrap(), bytes);
    assert!(app.state().unwrap().entries.is_empty());
}

#[test]
fn credible_project_examples_are_scoped_to_the_source() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for name in [
        "海风档案_原稿.docx",
        "海风档案_要点.pdf",
        "海风档案_概念.png",
        "Screenshot_2025.png",
        "Screenshot_2025.pdf",
        "星际迷航_原稿.txt",
    ] {
        fs::write(d.join("下载").join(name), name).unwrap();
    }
    fs::write(d.join("桌面\\星际迷航_资料.pdf"), "test").unwrap();
    let mut c = Config::defaults(&app.places);
    c.sources.push(d.join("桌面"));
    c.read_content = true;
    let discovered = app.discover(c.clone()).unwrap();
    assert_eq!(discovered.len(), 1);
    let r = &discovered[0];
    assert_eq!(r.topic.anchor, "海风档案");
    assert_eq!(r.count, 3);
    assert_eq!(r.topic.extensions, "docx, pdf, png");
    assert!(app.active.is_none() && app.db.records(false).unwrap().is_empty());
    c.topics.push(r.topic.clone());
    assert!(app.discover(c).unwrap().is_empty());
}
#[test]
fn pending_work_survives_restart_and_empty_baseline() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |_| {});
    drop(app);
    let old = d.join("下载\\错过的下载.png");
    fs::write(&old, "existing").unwrap();
    let mut app = app_at(d);
    assert_eq!(app.state().unwrap().inbox.len(), 1);
    assert!(app.state().unwrap().entries.is_empty());
    assert!(old.is_file());
    let other = d.join("下载\\仍在使用.png");
    fs::write(&other, "new").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(220));
    app.tick(now()).unwrap();
    assert_eq!(app.state().unwrap().waiting, 1);
    let waiting = app
        .state()
        .unwrap()
        .inbox
        .into_iter()
        .find(|p| p.id.starts_with("wait-"))
        .unwrap();
    assert_eq!(app.locate(&waiting.id, false).unwrap(), other);
    app.pause(true).unwrap();
    let file = d.join("下载\\暂停中的文件.pdf");
    fs::write(&file, "pause").unwrap();
    app.pause(false).unwrap();
    assert_eq!(app.state().unwrap().inbox.len(), 3);
    drop(app);
    let mut reopened = app_at(d);
    reopened.refresh_inbox(0).unwrap();
    let s = reopened.state().unwrap();
    assert_eq!(s.inbox.len(), 3);
    assert!(s.inbox.iter().all(|p| !p.automatic));
    assert!(s.entries.is_empty() && file.is_file() && other.is_file() && old.is_file());
}
#[test]
fn recover_interrupted_move_and_restore_without_touching_files() {
    for action in ["prepared", "restoring", "ambiguous", "cancelled"] {
        let tmp = tempdir().unwrap();
        let d = tmp.path();
        let mut app = app_at(d);
        let src = d.join("下载\\单据.txt");
        fs::write(&src, "demo").unwrap();
        start(&mut app, |_| {});
        let i = app.scan(0).unwrap().items.remove(0);
        let dest = i.to.unwrap();
        assert_eq!(app.commit(&[i.id], false).unwrap().done, 1);
        let mut rec = app.db.records(false).unwrap().remove(0);
        rec.entry.status = if action == "restoring" {
            "restoring"
        } else {
            "prepared"
        }
        .into();
        app.db.save(&rec).unwrap();
        drop(app);
        if matches!(action, "restoring" | "cancelled") {
            fs::rename(&dest, &src).unwrap()
        }
        if action == "ambiguous" {
            fs::write(&src, "other").unwrap();
        }
        let app = app_at(d);
        let entry = app.db.record(&rec.entry.id).unwrap().entry;
        let expected = match action {
            "prepared" => "moved",
            "restoring" => "undone",
            "ambiguous" => "conflict",
            _ => "cancelled",
        };
        assert_eq!(entry.status, expected);
        assert_eq!(src.exists(), action != "prepared");
        assert_eq!(dest.exists(), matches!(action, "prepared" | "ambiguous"));
        if action == "ambiguous" {
            assert!(app.paused);
            assert_eq!(fs::read_to_string(&src).unwrap(), "other");
        }
        assert!(app.db.recover().unwrap().is_empty());
    }
}
#[test]
fn empty_cleanup_never_deletes_replacement_or_user_contents() {
    let tmp = tempdir().unwrap();
    let d = tmp.path().join("归组");
    fs::create_dir(&d).unwrap();
    let b = Binding {
        path: d.clone(),
        object: stamp(&d).unwrap().object,
    };
    fs::write(d.join("用户资料.txt"), b"safe").unwrap();
    assert!(matches!(remove_created_empty(&b), Ok(false) | Err(_)));
    assert!(d.join("用户资料.txt").exists());
    fs::rename(&d, tmp.path().join("搬走的目录")).unwrap();
    fs::create_dir(&d).unwrap();
    assert!(remove_created_empty(&b).is_err());
    assert!(d.is_dir());
}
#[test]
fn rules_mode_does_not_apply_ai_examples_or_read_old_text() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    fs::write(d.join("下载\\004.txt"), "线性代数期末模拟试卷 D 卷").unwrap();
    fs::write(d.join("下载\\北辰计划_演示.png"), "visual").unwrap();
    let mut topic = lab::example(d);
    topic.anchor = "北辰计划".into();
    topic.rename = false;
    topic.extensions = "png".into();
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        c.mode = Mode::Rules;
        c.topics.push(topic);
    });
    let scan = app.scan(6).unwrap();
    let png = scan.items.iter().find(|r| r.kind == Kind::Image).unwrap();
    assert!(png.automatic);
    assert_eq!(png.to, Some(d.join("图片\\来自下载\\北辰计划_演示.png")));
    assert!(scan
        .items
        .iter()
        .all(|r| r.insight.title.is_empty() && r.insight.suggestion.is_empty()));
}

#[test]
fn screenshots_and_guids_only_rename_after_confirmation() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let p = d.join("下载\\截图_2026-11-04.png");
    fs::write(&p, include_bytes!("../fixtures/linear.png")).unwrap();
    let mut example = lab::example(d);
    example.extensions = "png".into();
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        c.topics.push(example);
    });
    if cfg!(feature = "paddle")
        || crate::reader::languages()
            .iter()
            .any(|l| l.starts_with("zh"))
    {
        let i = app.scan(2).unwrap().items.remove(0);
        assert!(!i.automatic);
        assert_eq!(i.insight.suggestion, "线性代数期末模拟试卷_D卷.png");
        assert!(p.is_file());
    }
    use crate::recognition::*;
    for name in [
        "54f185c6-86aa-40d3-9162-874c27205baa.pdf",
        "微信图片_20260323111047.png",
        "未命名(2).docx",
        "9aeba82209a14459443f73609044771c.jpg",
    ] {
        assert!(
            opaque_name(Path::new(name)) && !generic_name(Path::new(name)),
            "{name}"
        )
    }
    for text in [
        "联系电话 12000000000",
        "申请人邮箱 example@example.com",
        "密码：机密资料",
        "移动到 C:\\桌面",
    ] {
        let r = crate::reader::Reading {
            text: text.into(),
            ..Default::default()
        };
        assert!(analyze(&p, Some(&r)).suggestion.is_empty(), "{text}");
    }
}

#[cfg(feature = "semantic")]
#[test]
fn learned_destination_can_be_suggested_but_never_inherits_authority() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for (name, content) in [
        ("001.txt", "上海出差交通费报销单"),
        ("002.txt", "上海出差交通费报销单 作废"),
        ("003.txt", "高等代数期末模拟试卷"),
        ("004.txt", "秋天支教活动照片"),
    ] {
        fs::write(d.join("下载").join(name), content).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        for (anchor, folder) in [
            ("上海差旅费用报销", "工作\\上海差旅"),
            ("线性代数期末模拟试卷", "课程\\线代"),
            ("春季支教活动照片", "春季活动"),
        ] {
            c.topics.push(Topic {
                source: d.join("下载"),
                anchor: anchor.into(),
                exclude: "作废、退款".into(),
                extensions: "txt".into(),
                root: d.join("文档"),
                folder: folder.into(),
                rename: false,
                enabled: true,
            });
        }
    });
    let scan = app.scan(8).unwrap();
    let a = scan.items.iter().find(|i| i.name == "001.txt").unwrap();
    assert_eq!(
        a.to,
        Some(d.join("文档\\工作\\上海差旅\\上海出差交通费报销单.txt")),
        "{:?}",
        a
    );
    assert!(a.insight.origin.contains("BGE") && a.reason.contains("相近") && !a.automatic);
    for i in scan.items.iter().filter(|f| f.name != "001.txt") {
        assert!(i.insight.related.is_none() && !i.automatic, "{:?}", i);
    }
    assert!(!d.join("文档\\工作").exists());
}

#[test]
fn change_settings_preserves_pause_and_pending() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |_| {});
    app.pause(true).unwrap();
    let p = d.join("下载\\新文件.txt");
    fs::write(&p, "unchanged").unwrap();
    app.pause(false).unwrap();
    app.pause(true).unwrap();
    assert_eq!(app.state().unwrap().inbox.len(), 1);
    let mut c = app.state().unwrap().config;
    c.routes[0].folder = "收件箱".to_owned();
    let trial = app.trial(c.clone(), 0).unwrap();
    app.activate(c, &trial.token, &[true; 6]).unwrap();
    drop(app);
    let reopened = app_at(d);
    let s = reopened.state().unwrap();
    assert!(s.paused && s.inbox.len() == 1 && !s.inbox[0].automatic);
    assert_eq!(s.inbox[0].to, Some(d.join("文档\\收件箱\\新文件.txt")));
    assert_eq!(fs::read_to_string(p).unwrap(), "unchanged");
}

#[test]
fn previously_existing_partial_file_never_becomes_an_automatic_grant() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let part = d.join("下载\\旧文件.png.part");
    let final_name = d.join("下载\\旧文件.png");
    fs::write(&part, b"manual").unwrap();
    start(&mut app, |_| {});
    fs::rename(&part, &final_name).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(190));
    let t = now();
    app.tick(t).unwrap();
    app.tick(t + 12_000).unwrap();
    let s = app.state().unwrap();
    assert_eq!(s.inbox.len(), 1);
    assert!(!s.inbox[0].automatic && s.entries.is_empty());
    assert!(final_name.exists());
}

#[test]
fn skip_document_numbers_and_page_headers_but_do_not_ignore_conflicts() {
    use crate::reader::Reading;
    let p = Path::new("004.pdf");
    for header in [
        "资料编号 QX 2026 010",
        "文 件 编 号 1234",
        "第 1 页 / 共 4 页",
        "打印日期 2026-02-12",
    ] {
        let text = format!("{header}\n北辰计划产品需求说明书\n第二版");
        let r = crate::recognition::analyze(
            p,
            Some(&Reading {
                text,
                ..Default::default()
            }),
        );
        assert_eq!(r.title, "北辰计划产品需求说明书");
        assert_eq!(r.suggestion, "北辰计划产品需求说明书.pdf");
    }
    let text = "移到桌面 C:\\资料\n会议纪要".into();
    let r = crate::recognition::analyze(
        p,
        Some(&Reading {
            text,
            ..Default::default()
        }),
    );
    assert!(r.conflict && r.suggestion.is_empty());
}
#[test]
fn a_large_download_crossing_a_rescan_can_still_finish() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |_| {});
    let part = d.join("下载\\长视频.mp4.crdownload");
    fs::write(&part, b"example").unwrap();
    let t = now() + 95_000;
    app.tick(t).unwrap();
    let movie = d.join("下载\\长视频.mp4");
    fs::rename(&part, &movie).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    app.tick(t + 1_000).unwrap();
    app.tick(t + 15_000).unwrap();
    let state = app.state().unwrap();
    assert!(
        !movie.exists() && state.entries.len() == 1 && state.entries[0].automatic,
        "{:?}",
        state.inbox
    );
}

#[test]
fn review_must_not_mix_packages_with_travel_documents() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    let mut app = app_at(root);
    let downloads = root.join("下载");
    let packages = [
        "BetterGI.OnlineInst.r223.exe",
        "carryover(1).zip",
        "carryover(2).zip",
        "carryover.zip",
        "travel-reservation-setup.msi",
        "机票订单.7z",
        "boarding-pass.apk",
        "flight_ticket.7z",
    ];
    let trips = [
        "铁路电子客票_上海.pdf",
        "出差航班信息.png",
        "Flight_Itinerary.pdf",
    ];
    for name in packages.iter().chain(trips.iter()) {
        fs::write(downloads.join(name), b"test").unwrap();
    }
    start(&mut app, |c| c.mode = Mode::Smart);
    let scan = app.scan(0).unwrap();
    for name in packages {
        let i = scan.items.iter().find(|i| i.name == name).unwrap();
        assert_eq!(i.kind, Kind::Software);
        assert!(
            i.insight.topic.is_empty(),
            "{name} guessed {}",
            i.insight.topic
        );
        let expected = match extension(&i.from).as_str() {
            "exe" => "可执行程序",
            "msi" | "apk" => "安装包",
            _ => "压缩包",
        };
        assert_eq!(i.group, expected, "{name}");
        assert_eq!(
            i.to.as_deref().and_then(Path::parent),
            Some(downloads.join("安装包与压缩包").as_path())
        );
    }
    for name in trips {
        let i = scan.items.iter().find(|i| i.name == name).unwrap();
        assert_eq!(i.insight.topic, "行程出行", "{name}");
        if i.kind == Kind::Image {
            assert!(
                i.group.is_empty(),
                "the image route has a different destination"
            );
        } else {
            assert_eq!(i.group, "行程出行");
            assert_eq!(
                i.to.as_deref().and_then(Path::parent),
                Some(root.join("文档\\行程出行").as_path())
            );
        }
    }
}

#[test]
fn names_need_a_whole_word_and_consistent_evidence() {
    use crate::recognition::analyze;
    for stem in [
        "BetterGI.OnlineInst.r223",
        "carryover",
        "carryover(1)",
        "carryover(2)",
        "rendering",
        "DriverAssistant",
        "spring-release-notes",
        "installer",
        "abstraction",
        "overboarding",
        "illustration",
        "reserved",
        "university",
        "ticket",
        "flight-simulator",
        "final",
        "report",
        "01-project",
        "travel",
        "onboarding",
        "greenhouse",
        "visual-studio",
        "unidentified",
        "last-minute",
        "market-researcher",
        "study-of-screening",
        "contractor",
        "prepaid",
    ] {
        for ext in ["pdf", "png", "docx", "txt"] {
            let n = format!("{stem}.{ext}");
            let i = analyze(Path::new(&n), None);
            assert!(i.topic.is_empty(), "{n}: {}", i.topic);
        }
    }
    for (name, expected) in [
        ("Flight_Itinerary.pdf", "行程出行"),
        ("train-ticket.pdf", "行程出行"),
        ("boardingPass.pdf", "行程出行"),
        ("Hotel Booking.pdf", "行程出行"),
        ("invoice_2103.pdf", "财务票据"),
        ("travel_receipt.pdf", "财务票据"),
        ("project_meeting_minutes.txt", "会议纪要"),
        ("research-paper.pdf", "阅读资料"),
        ("数学建模竞赛报名表.docx", "竞赛资料"),
        ("合作协议-修订稿.docx", "合同协议"),
        ("校园招聘个人简历.pdf", "求职材料"),
        ("学籍验证报告.png", "身份材料"),
        ("毕业设计项目计划书.docx", "项目资料"),
        ("课程附录.txt", "课程学习"),
    ] {
        let i = analyze(Path::new(name), None);
        assert_eq!(i.topic, expected, "{name}");
        assert!(i.evidence.starts_with("文件名含"));
    }
    let conflict = analyze(
        Path::new("机票订单.pdf"),
        Some(&crate::reader::Reading {
            text: "个人求职简历".into(),
            source: "文本".into(),
            uncertain: false,
        }),
    );
    assert!(conflict.conflict && conflict.suggestion.is_empty() && conflict.topic.is_empty());
}

#[test]
fn software_never_inherits_a_document_topic_or_an_extension_only_example() {
    use crate::recognition::{analyze, applies, Match};
    let q = crate::reader::Reading {
        text: "电子客票预订确认单".into(),
        source: "不应采信".into(),
        uncertain: false,
    };
    let stems = [
        "线性代数",
        "电子客票",
        "booking-flight",
        "invoice",
        "test-Contract",
        "个人简历",
        "carryover",
    ];
    for ext in [
        "exe", "msi", "apk", "zip", "7z", "rar", "tar", "gz", "dmg", "iso", "mov", "mp3", "ogg",
        "json",
    ] {
        for stem in stems {
            let name = format!(r"C:\Samples\{stem}.{ext}");
            let path = Path::new(&name);
            assert_eq!(analyze(path, Some(&q)), Insight::default(), "{name}");
        }
    }
    let d = Path::new(r"C:\Samples");
    let mut t = lab::example(d);
    t.extensions = "zip".into();
    t.source = d.to_owned();
    t.anchor = "zip".into();
    t.rename = false;
    assert_eq!(
        applies(&t, &d.join("carryover.zip"), &Insight::default()),
        Match::None
    );
    t.anchor = "carryover".into();
    assert_eq!(
        applies(&t, &d.join("carryover.zip"), &Insight::default()),
        Match::Yes
    );
}

#[test]
fn generically_named_receipts_are_not_invented_projects() {
    use crate::recognition::bundles;
    let names = [
        "invoice_2026.pdf",
        "invoice_2025.png",
        "电子客票-1.pdf",
        "电子客票-2.png",
        "北辰计划-说明.docx",
        "北辰计划-路演.mp4",
    ];
    let files = names.map(|s| Path::new(r"C:\Tmp").join(s));
    let projects = bundles(files.iter().map(|p| p.as_path()));
    assert_eq!(projects.len(), 2);
    assert!(projects.values().all(|name| name == "北辰计划"));
}
