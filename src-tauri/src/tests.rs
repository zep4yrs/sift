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
        tone: String::new(),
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
                tone: String::new(),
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
            tone: String::new(),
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
        tone: String::new(),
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

#[test]
fn dossier_continuity_and_same_format() {
    for (n, mixed) in [
        (3, false),
        (80, true),
        (81, true),
        (500, true),
        (5_000, false),
    ] {
        let files: Vec<_> = (0..n)
            .map(|i| {
                let ext = if mixed && i % 2 == 0 { "docx" } else { "pdf" };
                Path::new(r"C:\Tmp").join(format!("北辰计划_资料{i:04}.{ext}"))
            })
            .collect();
        let started = std::time::Instant::now();
        let result = crate::recognition::bundles(files.iter().map(|p| p.as_path()));
        eprintln!(
            "dossier {n} ({mixed}) => {} in {:?}",
            result.len(),
            started.elapsed()
        );
        assert_eq!(result.len(), n);
        assert!(result.values().all(|anchor| anchor == "北辰计划"));
    }
}

#[test]
fn dossier_position_and_project_boundaries() {
    let files = [
        r"C:\Tmp\北辰计划_合同.pdf",
        r"C:\Tmp\预算_北辰计划.docx",
        r"C:\Tmp\现场_北辰计划.png",
        r"C:\Tmp\【北辰计划】签字页.pdf",
        r"C:\Tmp\财务-北辰计划-2025年.xlsx",
        r"C:\Tmp\星河计划_合同.pdf",
        r"C:\Tmp\预算_星河计划.docx",
        r"C:\Tmp\现场_星河计划.png",
        r"C:\Tmp\北辰计划_星河计划_对比.pdf",
        r"C:\Tmp\北辰计划_安装.zip",
        r"C:\Tmp\星河计划_工具.exe",
        r"C:\Else\北辰计划_待办.pdf",
        r"C:\Tmp\对账单_副本.pdf",
        r"C:\Tmp\会议纪要_副本.pdf",
    ]
    .map(std::path::PathBuf::from);
    for ordered in [
        files.clone().to_vec(),
        files.iter().rev().cloned().collect(),
    ] {
        let result = crate::recognition::bundles(ordered.iter().map(|p| p.as_path()));
        for (i, p) in files.iter().enumerate() {
            let expect = match i {
                0..=4 => Some("北辰计划"),
                5..=7 => Some("星河计划"),
                _ => None,
            };
            assert_eq!(result.get(&key(p)).map(String::as_str), expect, "{p:?}");
        }
    }
}

#[test]
fn dossier_generic_latin_dates_and_browser_copies_do_not_start_a_group() {
    let files = [
        "附件_扫描版.pdf",
        "附件_扫描版.docx",
        "新建_文档.pdf",
        "新建_文档.txt",
        "屏幕截图_20260120.png",
        "annual_report_2024.pdf",
        "annual_report_2025.pdf",
        "report_2025_01.xlsx",
        "report_2025_02.pdf",
        "客户资料_最终版.pdf",
        "客户资料_初稿.docx",
        "2025年_年度报告.pdf",
        "2026年_年度报告.pdf",
        "design_overview.pdf",
        "design_requirements.docx",
        "会议纪要_修订稿.pdf",
        "会议记录_修订稿.pdf",
        "孤帆计划_合同.pdf",
        "孤帆计划_合同(1).pdf",
        "孤帆计划_合同 (2).pdf",
        "项目资料_第130期.pdf",
        "项目资料_第131期.pdf",
        "LOGO_高清版.png",
        "样张_高清版.jpg",
        "隐私_13800138000.docx",
        "明细_13800138000.pdf",
        "资料文档-第003期-课程附录.txt",
    ]
    .map(|s| Path::new(r"C:\Tmp").join(s));
    let groups = crate::recognition::bundles(files.iter().map(|p| p.as_path()));
    assert!(groups.is_empty(), "{groups:#?}");
}

#[test]
fn dossier_title_evidence_requires_opt_in_and_carries_a_useful_name() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for (name, body) in [
        ("001.txt", "北辰计划 · 交付清单"),
        ("002.txt", "【北辰计划】项目总结"),
        ("003.txt", "北辰计划：会议记录"),
        ("004.txt", "星河计划 · 合同草案"),
    ] {
        fs::write(d.join("下载").join(name), body).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
    });
    assert!(app
        .scan(0)
        .unwrap()
        .items
        .iter()
        .all(|i| i.insight.bundle.is_empty()));
    let scan = app.scan(4).unwrap();
    for i in &scan.items {
        if i.name == "004.txt" {
            assert!(i.insight.bundle.is_empty());
            continue;
        }
        assert_eq!(i.group, "北辰计划", "{i:#?}");
        assert!(i.reason.contains("标题") && !i.automatic);
        let target = i.to.as_ref().unwrap();
        assert_eq!(
            target.parent(),
            Some(d.join(r"文档\项目资料\北辰计划").as_path())
        );
        assert_eq!(label(target), i.insight.suggestion);
        assert_ne!(label(target), i.name);
    }
    assert!(!d.join(r"文档\项目资料").exists());
}

#[test]
fn annual_titles_keep_entity_year_and_edition() {
    use crate::{reader::Reading, recognition::analyze};
    for (text, expected) in [
        ("星河科技2025年年度报告", "星河科技_2025_年度报告.txt"),
        (
            "星河科技股份有限公司\n2024年度报告（修订版）",
            "星河科技股份有限公司_2024_年度报告_修订版.txt",
        ),
        (
            "2023年度报告摘要\n星河科技有限公司",
            "星河科技有限公司_2023_年度报告_摘要.txt",
        ),
        (
            "星河科技 2025 年度报告（草案）",
            "星河科技_2025_年度报告_草案.txt",
        ),
        (
            "北辰集团2023年度报告（更正后）",
            "北辰集团_2023_年度报告_更正后.txt",
        ),
    ] {
        let i = analyze(
            Path::new("004.txt"),
            Some(&Reading {
                text: text.into(),
                source: "首行".into(),
                tone: String::new(),
                uncertain: false,
            }),
        );
        assert_eq!(i.suggestion, expected, "{i:?}");
        assert_eq!(i.bundle, expected.split('_').next().unwrap());
        assert_eq!(i.topic, "年度报告");
        assert!(!i.conflict);
    }
    for (name, text) in [
        ("北辰集团_2024年度报告.pdf", "星河科技2024年度报告"),
        ("星河科技_2025年度报告.pdf", "星河科技2024年度报告"),
        ("星河科技_2025年度报告摘要.pdf", "星河科技2025年度报告"),
        ("004.pdf", "星河科技2024年度报告\n北辰集团2025年度报告"),
    ] {
        let i = analyze(
            Path::new(name),
            Some(&Reading {
                text: text.into(),
                ..Default::default()
            }),
        );
        assert!(i.conflict && i.suggestion.is_empty(), "{name} => {i:?}");
    }
    let i = analyze(
        Path::new("004.txt"),
        Some(&Reading {
            text: "年度报告".into(),
            ..Default::default()
        }),
    );
    assert_eq!(i.suggestion, "年度报告.txt");
    assert!(i.bundle.is_empty());
}

#[test]
fn remembered_route_is_scoped_reversible_and_never_a_grant() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    for name in ["北辰计划_清单.pdf", "北辰计划_概览.pdf"] {
        fs::write(source.join(name), name).unwrap();
    }
    start(&mut app, |c| {
        c.sources.push(d.join("桌面"));
    });
    let scan = app.scan(0).unwrap();
    let mut ids = vec![];
    for i in scan.items {
        let mut edit = Choice::original(i.id);
        edit.target = Some(d.join("文档"));
        edit.folder = Some(r"工作\设计部".into());
        ids.push(app.customize(&edit).unwrap().id);
    }
    assert_eq!(app.commit(&ids, false).unwrap().done, 2);
    drop(app);
    let mut app = app_at(d);
    let name = "预算_北辰计划.pdf";
    fs::write(source.join(name), name).unwrap();
    fs::write(d.join("桌面").join(name), name).unwrap();
    let dest = d.join(r"文档\工作\设计部").join(name);
    let scan = app.scan(0).unwrap();
    let next = scan
        .items
        .iter()
        .find(|i| i.from == source.join(name))
        .unwrap();
    assert_eq!(next.to.as_ref(), Some(&dest), "{next:?}");
    assert!(next.reason.contains("历史") && !next.automatic);
    assert!(scan
        .items
        .iter()
        .any(|i| i.from == d.join("桌面").join(name) && i.to.as_ref() != Some(&dest)));
    assert!(!dest.exists());
    let entries = app.state().unwrap().entries;
    assert_eq!(app.undo(&[entries[0].id.clone()]).unwrap().done, 1);
    let scan = app.scan(0).unwrap();
    assert!(
        scan.items.iter().all(|i| !i.reason.contains("历史")),
        "{:?}",
        scan.items
    );
}

#[test]
fn project_folder_existing_ambiguous_and_replaced_are_not_implicit_grants() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let docs = d.join("文档");
    let existing = docs.join("北辰计划");
    fs::create_dir(&existing).unwrap();
    for name in ["北辰计划_清单.pdf", "北辰计划_概览.pdf"] {
        fs::write(d.join("下载").join(name), name).unwrap();
    }
    start(&mut app, |_| {});
    let scan = app.scan(0).unwrap();
    for i in &scan.items {
        assert_eq!(
            i.to.as_deref().and_then(Path::parent),
            Some(existing.as_path())
        );
        assert!(
            !i.automatic && i.state == State::Conflict && i.reason.contains("确认"),
            "{i:?}"
        );
    }
    assert_eq!(
        app.commit(&[scan.items[0].id.clone()], false).unwrap().done,
        0
    );
    let mut edit = Choice::original(scan.items[0].id.clone());
    edit.target = Some(docs.clone());
    edit.folder = Some("北辰计划".into());
    let plan = app.customize(&edit).unwrap();
    fs::rename(&existing, docs.join("原件")).unwrap();
    fs::create_dir(&existing).unwrap();
    assert_eq!(app.commit(&[plan.id], false).unwrap().done, 0);
    fs::create_dir_all(docs.join(r"项目资料\北辰计划")).unwrap();
    let scan = app.scan(0).unwrap();
    assert!(scan
        .items
        .iter()
        .all(|i| i.state == State::Conflict && i.reason.contains("多个") && !i.automatic));
    assert!(fs::read_dir(&existing).unwrap().next().is_none());
}

#[test]
fn project_untrusted_folder_inside_software_does_not_receive_files() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let project = d.join(r"文档\北辰计划");
    fs::create_dir_all(project.join(".git")).unwrap();
    for n in ["北辰计划_报告.pdf", "北辰计划_记录.txt"] {
        fs::write(d.join("下载").join(n), n).unwrap();
    }
    start(&mut app, |_| {});
    let scan = app.scan(0).unwrap();
    assert!(scan.items.iter().all(|i| !i.automatic
        && i.to.as_ref().is_none_or(|p| !child_of(p, &project))
        || i.state == State::Conflict));
    assert_eq!(fs::read_dir(project).unwrap().count(), 1);
}

fn with_preferences(c: &mut Config, changes: serde_json::Value) {
    let mut v = serde_json::to_value(&*c).unwrap();
    for (k, value) in changes.as_object().unwrap() {
        v[k] = value.clone();
    }
    *c = serde_json::from_value(v).unwrap();
}

#[test]
fn old_preferences_are_migrated_without_widening_access() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let app = app_at(d);
    let mut old = serde_json::to_value(Config::defaults(&app.places)).unwrap();
    for k in [
        "useHistory",
        "reportStyle",
        "keepIndex",
        "autoIndex",
        "mediaTags",
    ] {
        old.as_object_mut().unwrap().remove(k);
    }
    let c: Config = serde_json::from_value(old).unwrap();
    let new = serde_json::to_value(c).unwrap();
    assert_eq!(new["useHistory"], false);
    assert_eq!(new["keepIndex"], false);
    assert_eq!(new["autoIndex"], false);
    assert_eq!(new["mediaTags"], false);
    assert_eq!(new["reportStyle"], "company");
}
#[test]
fn personal_report_style_adapts_only_in_preview() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    for (n, year) in [("001.txt", 2023), ("002.txt", 2024)] {
        fs::write(source.join(n), format!("星河科技{year}年度报告")).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        with_preferences(
            c,
            serde_json::json!({"reportStyle":"adaptive","useHistory":true}),
        );
    });
    let mut ids = vec![];
    for i in app.scan(4).unwrap().items {
        let year = if i.name == "001.txt" { 2023 } else { 2024 };
        let mut choice = Choice::original(i.id);
        choice.custom_name = Some(format!("{year} 年报.txt"));
        ids.push(app.customize(&choice).unwrap().id);
    }
    assert_eq!(app.commit(&ids, false).unwrap().done, 2);
    fs::write(source.join("003.txt"), "星河科技2025年度报告（修订版）").unwrap();
    fs::write(source.join("004.txt"), "北辰集团2025年度报告").unwrap();
    let scan = app.scan(2).unwrap();
    let a = scan.items.iter().find(|i| i.name == "003.txt").unwrap();
    assert_eq!(a.insight.suggestion, "2025 年报_修订版.txt");
    assert!(a.reason.contains("历史") && !a.automatic);
    assert_eq!(
        scan.items
            .iter()
            .find(|i| i.name == "004.txt")
            .unwrap()
            .insight
            .suggestion,
        "北辰集团_2025_年度报告.txt"
    );
    let mut c = app.active.as_ref().unwrap().config.clone();
    with_preferences(
        &mut c,
        serde_json::json!({"useHistory":false,"reportStyle":"year"}),
    );
    let plan = app.trial(c, 3).unwrap();
    let a = plan.items.iter().find(|i| i.name == "003.txt").unwrap();
    assert_eq!(a.insight.suggestion, "2025_星河科技_年度报告_修订版.txt");
    assert!(!a.reason.contains("历史"));
}

#[test]
fn project_evidence_mismatch_and_exceptions_never_grant_auto() {
    use crate::{
        reader::Reading,
        recognition::{analyze, applies, Match},
    };
    let root = Path::new(r"C:\Tmp");
    let mut t = lab::example(root);
    t.extensions = "txt".into();
    t.rename = false;
    t.anchor = "北辰计划".into();
    t.exclude = String::new();
    for (filename, title) in [
        ("北辰计划_清单.txt", "星河计划_产品需求"),
        ("北辰计划_星河计划_对比.txt", ""),
        ("北辰计划_对比.txt", "北辰计划与星河计划对比表"),
    ] {
        let p = t.source.join(filename);
        let r = Reading {
            text: title.into(),
            ..Default::default()
        };
        let i = analyze(&p, (!title.is_empty()).then_some(&r));
        assert_ne!(applies(&t, &p, &i), Match::Yes, "{filename} and {title}");
    }
    t.anchor = "Sift".into();
    assert_eq!(
        applies(&t, &t.source.join("Sifter_说明.txt"), &Insight::default()),
        Match::None
    );
    assert_eq!(
        applies(&t, &t.source.join("Sift_说明.txt"), &Insight::default()),
        Match::Yes
    );
    t.anchor = "星河科技".into();
    t.rename = true;
    for s in [
        "星河科技2025年度报告摘要",
        "星河科技2024年度报告（修订版）",
        "星河科技2026年度报告草案",
    ] {
        let p = t.source.join("001.txt");
        let i = analyze(
            &p,
            Some(&Reading {
                text: s.into(),
                ..Default::default()
            }),
        );
        assert_ne!(applies(&t, &p, &i), Match::Yes, "{s}");
    }
}

#[test]
fn heading_index_requires_consent_and_file_identity() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    for (name, body) in [
        ("001.txt", "北辰计划_首份合同"),
        ("002.txt", "北辰计划_末次预算"),
    ] {
        fs::write(source.join(name), body).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.keep_index = true;
    });
    let first = app.scan(1).unwrap();
    assert_eq!(
        first
            .items
            .iter()
            .filter(|i| !i.insight.title.is_empty())
            .count(),
        1
    );
    drop(app);
    let mut app = app_at(d);
    let next = app.scan(0).unwrap();
    assert_eq!(
        next.items
            .iter()
            .filter(|i| !i.insight.title.is_empty())
            .count(),
        1
    );
    assert_eq!(serde_json::to_value(&next).unwrap()["remaining"], 1);
    let last = app.scan(1).unwrap();
    assert_eq!(
        last.items
            .iter()
            .filter(|i| !i.insight.title.is_empty())
            .count(),
        2
    );
    fs::write(source.join("001.txt"), "不同的文件以及不同的标题").unwrap();
    let changed = app.scan(0).unwrap();
    assert!(changed
        .items
        .iter()
        .find(|i| i.name == "001.txt")
        .unwrap()
        .insight
        .title
        .is_empty());
    assert_eq!(serde_json::to_value(&changed).unwrap()["remaining"], 1);
    let mut c = app.active.as_ref().unwrap().config.clone();
    c.keep_index = false;
    let plan = app.trial(c.clone(), 0).unwrap();
    app.activate(c, &plan.token, &[true; 6]).unwrap();
    drop(app);
    let mut app = app_at(d);
    let off = app.scan(0).unwrap();
    assert!(off.items.iter().all(|i| i.insight.title.is_empty()));
    assert_eq!(serde_json::to_value(&off).unwrap()["remaining"], 2);
    assert!(app.db.records(false).unwrap().is_empty());
}

#[test]
fn default_no_cached_headings_and_held_files_skip_index() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for name in ["001.txt", "002.txt", "003.txt"] {
        fs::write(d.join("下载").join(name), "海风档案_资料摘要").unwrap();
    }
    fs::create_dir_all(d.join(r"下载\软件\.git")).unwrap();
    fs::write(d.join(r"下载\软件\004.txt"), "不应被识别").unwrap();
    start(&mut app, |c| {
        c.read_content = true;
    });
    let scan = app.scan(2).unwrap();
    app.keep(
        &[scan
            .items
            .iter()
            .find(|i| i.name == "001.txt")
            .unwrap()
            .id
            .clone()],
        true,
    )
    .unwrap();
    drop(app);
    let mut app = app_at(d);
    let scan = app.scan(0).unwrap();
    assert!(scan.items.iter().all(|i| i.insight.title.is_empty()));
    assert_eq!(serde_json::to_value(&scan).unwrap()["remaining"], 2);
    assert_eq!(scan.folders, 1);
    assert!(!scan.token.is_empty());
}

#[test]
fn saved_titles_are_searchable_and_erasable_without_touching_history() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let path = d.join(r"下载\详细资料.txt");
    let title = "人工智能在教育中的应用研究论文";
    fs::write(&path, format!("{title}\n正文不得保留")).unwrap();
    start(&mut app, |c| {
        c.read_content = true;
        c.keep_index = true;
    });
    let plan = app.scan(1).unwrap();
    assert_eq!(
        app.commit(&[plan.items[0].id.clone()], false).unwrap().done,
        1
    );
    drop(app);
    let mut app = app_at(d);
    let state = serde_json::to_value(app.state().unwrap()).unwrap();
    assert_eq!(state["entries"][0]["heading"], title);
    assert!(!state.to_string().contains("正文不得保留"));
    app.index_control("clear", "").unwrap();
    let state = serde_json::to_value(app.state().unwrap()).unwrap();
    assert!(!state.to_string().contains(title));
    let id = state["entries"][0]["id"].as_str().unwrap();
    assert_eq!(app.undo(&[id.into()]).unwrap().done, 1);
    assert_eq!(
        fs::read_to_string(path).unwrap(),
        format!("{title}\n正文不得保留")
    );
}

#[cfg(feature = "paddle")]
#[test]
fn blue_cover_without_a_title_is_a_search_hint_only() {
    // An ordinary Windows 24-bit DIB without text.
    let mut bmp = vec![0u8; 54 + 96 * 96 * 3];
    let size = bmp.len() as u32;
    bmp[0..2].copy_from_slice(b"BM");
    for (offset, value) in [(2, size), (10, 54), (14, 40), (18, 96), (22, 96)] {
        bmp[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bmp[26] = 1;
    bmp[28] = 24;
    for pixel in bmp[54..].as_chunks_mut::<3>().0 {
        pixel.copy_from_slice(&[218, 95, 17]);
    }
    let reading = crate::reader::decode("bmp", &bmp).unwrap();
    let i = crate::recognition::analyze(Path::new("004.bmp"), Some(&reading));
    assert_eq!(serde_json::to_value(&i).unwrap()["tone"], "蓝色");
    assert!(i.topic.is_empty() && i.suggestion.is_empty());
}

#[test]
fn background_queue_cancellation_and_stale_input_never_write_or_publish() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for n in ["001.txt", "002.txt", "003.txt"] {
        fs::write(d.join("下载").join(n), "北辰计划_三月会议纪要").unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.keep_index = true;
    });
    let scan = app.scan(0).unwrap();
    assert!(app.index_control("start", "old-token").is_err());
    app.index_control("start", &scan.token).unwrap();
    let first = app.next_index_job().unwrap();
    app.index_control("pause", "").unwrap();
    app.accept_index(first.run());
    assert_eq!(app.index_progress().processed, 0);
    assert!(app.next_index_job().is_none());
    app.index_control("resume", "").unwrap();
    let first = app.next_index_job().unwrap().run();
    fs::write(d.join(r"下载\001.txt"), "新文件").unwrap();
    app.accept_index(first);
    assert_eq!(app.index_progress().skipped, 1);
    assert_eq!(app.index_progress().saved, 0);
    let second = app.next_index_job().unwrap().run();
    app.index_control("stop", "").unwrap();
    app.accept_index(second);
    assert_eq!(app.index_progress().saved, 0);
    assert_eq!(app.index_progress().phase, "idle");
    assert!(app.db.records(false).unwrap().is_empty());
    assert_eq!(fs::read_dir(d.join("下载")).unwrap().count(), 3);
}

#[test]
fn academic_subject_is_not_necessarily_a_course() {
    let tmp = tempdir().unwrap();
    let mut example = lab::example(tmp.path());
    example.anchor = "人工智能".into();
    example.rename = false;
    for name in [
        "人工智能应用研究论文.pdf",
        "人工智能与机器学习文献综述.pdf",
        "计算机网络学术论文.pdf",
    ] {
        let path = example.source.join(name);
        let i = crate::recognition::analyze(&path, None);
        assert!(!i.conflict && i.topic == "阅读资料", "{i:?}");
        assert_ne!(
            crate::recognition::applies(&example, &path, &i),
            crate::recognition::Match::Yes
        );
    }
    assert!(crate::recognition::analyze(Path::new("人工智能_旅行计划.pdf"), None).conflict);
    assert_eq!(
        crate::recognition::analyze(Path::new("人工智能期末试卷.pdf"), None).topic,
        "人工智能 / 试卷与答案"
    );
}

#[test]
fn preview_only_duplicate_checks_and_safe_folder_consent() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let from = d.join("下载");
    for (name, content) in [
        ("字体.zip", "1234"),
        ("字体(1).zip", "1234"),
        ("字体(2).zip", "5678"),
        ("别的软件.exe", "1234"),
        ("北辰计划_说明.pdf", "清单"),
        ("预算_北辰计划.xlsx", "预算"),
        ("demo.dll", "1234"),
        ("old-1.txt", "原件"),
        ("old-2.txt", "原件"),
        ("old-3.txt", "原件"),
    ] {
        fs::write(from.join(name), content).unwrap();
    }
    let target = d.join(r"文档\北辰计划");
    fs::create_dir_all(&target).unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let find = |name: &str| {
        scan.items
            .iter()
            .find(|i| i.name == name)
            .unwrap()
            .id
            .clone()
    };
    app.keep(&[find("old-3.txt")], true).unwrap();
    fs::write(from.join("old-2.txt"), "changed").unwrap();
    let dup = app.compare_copies(&scan.token).unwrap();
    assert_eq!(dup.groups.len(), 1);
    let mut ids = dup.groups[0].clone();
    ids.sort();
    let mut expected = vec![find("字体.zip"), find("字体(1).zip")];
    expected.sort();
    assert_eq!(ids, expected);
    assert!(app.compare_copies("old-token").is_err());
    let projects = [find("北辰计划_说明.pdf"), find("预算_北辰计划.xlsx")];
    assert!(app
        .confirm_existing(&[projects[0].clone(), expected[0].clone()])
        .is_err());
    assert!(app
        .confirm_existing(&[projects[0].clone(), projects[0].clone()])
        .is_err());
    let verified = app.confirm_existing(&projects).unwrap();
    assert_eq!(verified.len(), 2);
    assert!(verified
        .iter()
        .all(|i| i.state == State::Review && !i.automatic));
    assert_eq!(fs::read_dir(&target).unwrap().count(), 0);
    let ids = verified.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    fs::write(target.join("预算_北辰计划.xlsx"), "already here").unwrap();
    let result = app.commit(&ids, false).unwrap();
    assert_eq!(result.done, 1);
    assert_eq!(result.issues.len(), 1);
    assert_eq!(
        fs::read_to_string(target.join("预算_北辰计划.xlsx")).unwrap(),
        "already here"
    );
    assert!(from.join("字体.zip").exists() && from.join("字体(1).zip").exists());
    start(&mut app, |_| {});
    let scan = app.scan(0).unwrap();
    assert!(app.compare_copies(&scan.token).is_err());
}

#[test]
#[ignore = "physical volume test, run explicitly on a local temporary NTFS directory"]
fn physical_scale_preview_move_restore() {
    use std::time::Instant;
    let count: usize = 5000;
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let download = d.join("下载");
    let name = |i: usize| format!("北辰计划_物料{i:04}.txt");
    let bytes = |i: usize| format!("样本编号 {i} — Sift 可逆归档验收\r\n");
    for i in 0..count {
        fs::write(download.join(name(i)), bytes(i)).unwrap();
    }
    let nested = download.join("自建项目");
    fs::create_dir(&nested).unwrap();
    fs::write(nested.join("package.json"), "{}").unwrap();
    let clock = Instant::now();
    start(&mut app, |c| c.read_content = false);
    eprintln!("scale setup {count} {:?}", clock.elapsed());
    let clock = Instant::now();
    let scan = app.scan(0).unwrap();
    assert_eq!(scan.folders, 1);
    let ids: Vec<_> = scan
        .items
        .iter()
        .filter(|i| !i.directory && i.state == State::Ready && i.group == "北辰计划")
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(ids.len(), count);
    assert_eq!(fs::read_dir(&download).unwrap().count(), count + 1);
    eprintln!("scale preview {count} {:?}", clock.elapsed());
    let clock = Instant::now();
    let report = app.commit(&ids, false).unwrap();
    assert_eq!(report.done, count, "{:?}", report.issues.first());
    eprintln!("scale commit {count} {:?}", clock.elapsed());
    let clock = Instant::now();
    let state = app.state().unwrap();
    let undo: Vec<_> = state.entries.iter().map(|r| r.id.clone()).collect();
    assert_eq!(undo.len(), count);
    eprintln!("scale state {count} {:?}", clock.elapsed());
    for i in 0..count {
        let to = d.join(r"文档\项目资料\北辰计划").join(name(i));
        assert_eq!(fs::read_to_string(&to).unwrap(), bytes(i));
        assert!(!download.join(name(i)).exists());
    }
    let clock = Instant::now();
    let result = app.undo(&undo).unwrap();
    assert_eq!(result.done, count, "{:?}", result.issues.first());
    eprintln!("scale undo {count} {:?}", clock.elapsed());
    for i in 0..count {
        assert_eq!(
            fs::read_to_string(download.join(name(i))).unwrap(),
            bytes(i)
        )
    }
    assert_eq!(
        fs::read_to_string(nested.join("package.json")).unwrap(),
        "{}"
    );
    assert_eq!(
        app.scan(0)
            .unwrap()
            .items
            .iter()
            .filter(|i| i.state == State::Held)
            .count(),
        count
    );
}

#[test]
fn bulk_evidence_keeps_exceptions_and_stale_holds_out() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let sample = d.join(r"下载\线性代数期末模拟试卷_答案.pdf");
    fs::write(&sample, "fixture").unwrap();
    let other = d.join(r"下载\我的备忘录.txt");
    fs::write(&other, "retained").unwrap();
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        c.topics.push(lab::example(d));
    });
    let scan = app.scan(0).unwrap();
    let excluded = scan.items.iter().find(|i| i.from == sample).unwrap();
    assert!(
        excluded.insight.conflict && excluded.state != State::Ready && !excluded.automatic,
        "{excluded:?}"
    );
    let original = scan.items.into_iter().find(|i| i.from == other).unwrap();
    let selection = [original.id];
    app.keep(&selection, true).unwrap();
    assert!(!app.commit(&selection, false).is_ok_and(|r| r.done > 0));
    assert_eq!(fs::read_to_string(&other).unwrap(), "retained");
}

#[test]
fn same_stem_in_separate_formats_is_a_pair_but_browser_copies_are_not() {
    let files = [
        r"C:\Temp\北辰计划.pdf",
        r"C:\Temp\北辰计划.png",
        r"C:\Temp\星河计划.pdf",
        r"C:\Temp\星河计划(2).pdf",
    ]
    .map(Path::new);
    let result = crate::recognition::bundles(files.iter().copied());
    assert_eq!(result.len(), 2);
    assert!(result.values().all(|s| s == "北辰计划"));
}

#[test]
fn batch_stop_at_file_boundary_keeps_a_reversible_partial_result() {
    use std::sync::atomic::Ordering;
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let names = ["甲.txt", "乙.txt", "丙.txt", "丁.txt", "戊.txt"];
    for name in names {
        fs::write(d.join("下载").join(name), name).unwrap()
    }
    start(&mut app, |_| {});
    let ids: Vec<_> = app
        .scan(0)
        .unwrap()
        .items
        .iter()
        .map(|i| i.id.clone())
        .collect();
    let cancel = app.cancel.clone();
    let mut ticks = Vec::new();
    let report = app
        .commit_with_progress(&ids, false, |p| {
            ticks.push(p.processed);
            if p.processed == 3 {
                cancel.store(true, Ordering::Release);
            }
        })
        .unwrap();
    assert!(report.issues.is_empty());
    assert_eq!((report.done, report.stopped), (3, 2));
    assert_eq!(ticks, [0, 1, 2, 3]);
    assert_eq!(fs::read_dir(d.join("下载")).unwrap().count(), 2);
    let entries = app.state().unwrap().entries;
    let undo: Vec<_> = entries.iter().map(|i| i.id.clone()).collect();
    assert_eq!(undo.len(), 3);
    let stop = app.cancel.clone();
    let report = app
        .undo_with_progress(&undo, |p| {
            if p.processed == 1 {
                stop.store(true, Ordering::Release)
            }
        })
        .unwrap();
    assert_eq!((report.done, report.stopped), (1, 2));
    let rest: Vec<_> = app
        .state()
        .unwrap()
        .entries
        .iter()
        .filter(|i| i.status == "moved")
        .map(|i| i.id.clone())
        .collect();
    assert_eq!(app.undo(&rest).unwrap().done, 2);
    for name in names {
        assert_eq!(fs::read_to_string(d.join("下载").join(name)).unwrap(), name)
    }
}

#[test]
fn forget_a_habit_scopes_the_cutoff_without_erasing_history_or_undo() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for project in ["北辰计划", "星河计划"] {
        for suffix in ["清单", "预算"] {
            let name = format!("{project}_{suffix}.txt");
            fs::write(d.join("下载").join(&name), &name).unwrap();
        }
    }
    start(&mut app, |_| {});
    let ids: Vec<_> = app
        .scan(0)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.id)
        .collect();
    assert_eq!(app.commit(&ids, false).unwrap().done, 4);
    let prefs = app.habits().unwrap();
    assert_eq!(prefs.len(), 2);
    let beichen = prefs.iter().find(|p| p.project == "北辰计划").unwrap();
    assert_eq!(beichen.count, 2);
    assert!(app.forget_habit("invented").is_err());
    app.forget_habit(&beichen.id).unwrap();
    drop(app);
    let mut app = app_at(d);
    assert_eq!(app.habits().unwrap()[0].project, "星河计划");
    assert_eq!(app.habits().unwrap().len(), 1);
    for project in ["北辰计划", "星河计划"] {
        let name = format!("{project}_复盘.txt");
        fs::write(d.join("下载").join(&name), &name).unwrap();
    }
    let scan = app.scan(0).unwrap();
    assert!(scan
        .items
        .iter()
        .all(|i| i.reason.contains("历史") == i.name.contains("星河") && !i.automatic));
    let records = app.state().unwrap().entries;
    assert_eq!(records.len(), 4);
    assert_eq!(
        app.undo(&records.iter().map(|r| r.id.clone()).collect::<Vec<_>>())
            .unwrap()
            .done,
        4
    );
    assert!(app.habits().unwrap().is_empty());
}

#[test]
fn additional_software_markers_added_after_scan_block_commit_and_restore() {
    for marker in [
        ".hg",
        "go.work",
        "build.gradle",
        "pnpm-lock.yaml",
        "electron.asar",
        "unins000.dat",
        "steam_api.dll",
    ] {
        let tmp = tempdir().unwrap();
        let d = tmp.path();
        let mut app = app_at(d);
        let name = d.join(r"下载\北辰.txt");
        fs::write(&name, b"keep").unwrap();
        start(&mut app, |_| {});
        let ids = app
            .scan(0)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>();
        fs::write(d.join("下载").join(marker), b"manifest").unwrap();
        let report = app.commit(&ids, false).unwrap();
        assert_eq!(report.done, 0, "{marker}");
        assert_eq!(fs::read(&name).unwrap(), b"keep");
    }
}

#[test]
fn batch_still_rechecks_new_ancestor_markers_between_files() {
    for protect_source in [true, false] {
        let tmp = tempdir().unwrap();
        let d = tmp.path();
        let mut app = app_at(d);
        let src = d.join("下载");
        let receiver = d.join("文档");
        for n in 0..9 {
            fs::write(src.join(format!("星河计划_草图{n}.txt")), n.to_string()).unwrap();
        }
        start(&mut app, |_| {});
        let ids = app
            .scan(0)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.id)
            .collect::<Vec<_>>();
        let marker = if protect_source {
            src.join("go.mod")
        } else {
            receiver.join("Cargo.toml")
        };
        let report = app
            .commit_with_progress(&ids, false, |p| {
                if p.processed == 3 {
                    fs::write(&marker, "stop").unwrap();
                }
            })
            .unwrap();
        assert_eq!((report.done, report.issues.len()), (3, 6), "{report:?}");
        assert_eq!(fs::read_to_string(&marker).unwrap(), "stop");
        assert_eq!(app.state().unwrap().entries.len(), 3);
    }
}

#[test]
fn batch_guard_notices_new_marker_for_undo_and_allows_no_more() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for n in 0..7 {
        fs::write(
            d.join("下载").join(format!("星河计划_资料{n}.txt")),
            n.to_string(),
        )
        .unwrap();
    }
    start(&mut app, |_| {});
    let ids = app
        .scan(0)
        .unwrap()
        .items
        .into_iter()
        .map(|i| i.id)
        .collect::<Vec<_>>();
    assert_eq!(app.commit(&ids, false).unwrap().done, 7);
    let undo = app
        .state()
        .unwrap()
        .entries
        .into_iter()
        .map(|i| i.id)
        .collect::<Vec<_>>();
    let report = app
        .undo_with_progress(&undo, |p| {
            if p.processed == 2 {
                fs::create_dir(d.join("文档").join(".git")).unwrap()
            }
        })
        .unwrap();
    assert_eq!((report.done, report.issues.len()), (2, 5), "{report:?}");
}

fn fixture_book(parts: &[(&str, &str)]) -> Vec<u8> {
    use std::io::{Cursor, Write};
    let mut zip = zip::ZipWriter::new(Cursor::new(Vec::new()));
    for (name, text) in parts {
        zip.start_file(*name, zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(text.as_bytes()).unwrap();
    }
    zip.finish().unwrap().into_inner()
}
#[test]
fn native_office_metadata_and_first_heading_beat_template_boilerplate() {
    let examples = [
        ("docx",fixture_book(&[("word/document.xml",r#"<w:document xmlns:w="w"><w:p><w:r><w:t>文档编号：2026-02</w:t></w:r></w:p><w:p><w:r><w:t>星河科技</w:t></w:r><w:r><w:t>2025年度报告</w:t></w:r></w:p></w:document>"#)]),"星河科技_2025_年度报告.docx"),
        ("xlsx",fixture_book(&[("xl/worksheets/sheet1.xml",r#"<worksheet><sheetData><row><c t="inlineStr"><is><t>北辰计划_财务预算</t></is></c></row></sheetData></worksheet>"#)]),"北辰计划_财务预算.xlsx"),
        ("xlsx",fixture_book(&[("xl/sharedStrings.xml","<sst><si><t>无关历史批注</t></si><si><t>北辰计划_年度预算</t></si></sst>"),("xl/worksheets/sheet1.xml",r#"<worksheet><sheetData><row><c t="s"><v>1</v></c></row></sheetData></worksheet>"#)]),"北辰计划_年度预算.xlsx"),
        ("pptx",fixture_book(&[("ppt/slides/slide1.xml",r#"<p:sld xmlns:p="p" xmlns:a="a"><p:sp><a:p><a:r><a:t>预算 &amp; 成本 &#x5206;析</a:t></a:r></a:p></p:sp></p:sld>"#)]),"预算&成本分析.pptx"),
        ("md",b"---\ntitle: \"Project Aurora / Release\"\ndate: 2026-01-01\n---\n# Project Aurora notes".to_vec(),"Project Aurora notes.md"),
        ("md","---\ntitle: '星河计划_开题报告'\ntags: []\n---\n内容摘要".as_bytes().to_vec(),"星河计划_开题报告.md"),
        ("tex",r"\documentclass{article}
\title{北辰计划阶段总结}
\begin{document}".as_bytes().to_vec(),"北辰计划阶段总结.tex"),
        ("txt",std::iter::once(0xfeff).chain("项目验收报告".encode_utf16()).flat_map(u16::to_be_bytes).collect(),"项目验收报告.txt"),
    ];
    for (ext, bytes, expected) in examples {
        let r = crate::reader::decode(ext, &bytes).unwrap_or_else(|e| panic!("{expected} {e:#}"));
        let i = crate::recognition::analyze(
            &Path::new("C:\\tests").join(format!("004.{ext}")),
            Some(&r),
        );
        assert_eq!(i.suggestion, expected, "reading={r:?} {i:?}");
    }
}

#[test]
fn epub_metadata_only_no_chapter_extraction_or_external_reference() {
    let xml =
        r#"<container><rootfiles><rootfile full-path="OPS/book.opf"/></rootfiles></container>"#;
    let meta = r#"<package xmlns:dc="D"><metadata><dc:title>城市与森林</dc:title><dc:creator>示例作者</dc:creator></metadata></package>"#;
    let book = fixture_book(&[
        ("META-INF/container.xml", xml),
        ("OPS/book.opf", meta),
        ("OPS/page.xhtml", "<h1>无关章节标题</h1>"),
    ]);
    let r = crate::reader::decode("epub", &book).unwrap();
    assert_eq!(r.text, "城市与森林");
    let i = crate::recognition::analyze(Path::new(r"C:\tests\004.epub"), Some(&r));
    assert_eq!(i.suggestion, "城市与森林.epub");
    assert_eq!(i.topic, "阅读资料");
    for bad in [
        "../outside.opf",
        "http://host.invalid/book.opf",
        "OPS\\book.opf",
        "C:/book.opf",
    ] {
        let broken = fixture_book(&[
            ("META-INF/container.xml", &xml.replace("OPS/book.opf", bad)),
            (bad, meta),
        ]);
        assert!(crate::reader::decode("epub", &broken).is_err());
    }
}

#[test]
fn evidence_scoped_to_actual_preview_destination_not_default_template() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    for name in ["星河科技2024年度报告.pdf", "星河科技2025年度报告.pdf"] {
        fs::write(d.join("下载").join(name), name).unwrap();
    }
    let config = Config::defaults(&app.places);
    let recs = app.discover(config.clone()).unwrap();
    assert_eq!(recs.len(), 1);
    assert_eq!(recs[0].topic.folder, r"公司研究\星河科技");
    let mut scan = app.trial(config.clone(), 0).unwrap();
    scan.items[0].to = Some(d.join(r"文档\不同去向\年报.pdf"));
    assert!(crate::recognition::discover(&scan.items, &config).is_empty());
}

#[test]
fn keep_loose_companions_and_split_volumes_together() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let dls = d.join("下载");
    let coupled = [
        ("海风之夜.mp4", "海风之夜.zh-CN.srt"),
        ("短剧.mkv", "短剧.ass"),
        ("星汉.mp3", "星汉.lrc"),
        ("专辑.flac", "专辑.cue"),
        ("底片.cr2", "底片.xmp"),
        ("照片.jpg", "照片.mov"),
        ("创作.zip", "创作.z01"),
        ("素材.rar", "素材.r00"),
        ("原画.7z.003", "原画.7z.012"),
        ("光盘.part222.rar", "光盘.part223.rar"),
    ];
    for (x, y) in coupled {
        for n in [x, y] {
            fs::write(dls.join(n), n).unwrap();
        }
    }
    fs::write(dls.join("单独的照片.jpg"), b"single").unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    for (x, y) in coupled {
        for n in [x, y] {
            let item = scan.items.iter().find(|i| i.name == n).unwrap();
            assert!(
                matches!(item.state, State::Protected | State::Waiting) && !item.automatic,
                "{n} {item:?}"
            );
        }
    }
    assert!(scan
        .items
        .iter()
        .any(|i| i.name == "单独的照片.jpg" && i.state == State::Ready));
    assert_eq!(scan.remaining, 1);
    let id = scan
        .items
        .into_iter()
        .find(|i| i.name == "单独的照片.jpg")
        .unwrap()
        .id;
    fs::write(dls.join("单独的照片.xmp"), b"later").unwrap();
    assert_eq!(app.commit(&[id], false).unwrap().done, 0);
    assert!(dls.join("单独的照片.jpg").exists());
}

#[test]
fn download_signal_cannot_break_a_preexisting_subtitle_set() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let dls = d.join("下载");
    fs::write(dls.join("月球散步.srt"), b"sidecar").unwrap();
    start(&mut app, |_| {});
    let file = dls.join("月球散步.mp4");
    let temp = dls.join("月球散步.mp4.crdownload");
    let t = now();
    fs::write(&temp, b"video").unwrap();
    std::thread::sleep(std::time::Duration::from_millis(140));
    fs::rename(&temp, &file).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(200));
    for i in 0..6 {
        app.tick(t + i * 4400).unwrap();
    }
    assert!(file.is_file());
    assert!(dls.join("月球散步.srt").is_file());
    assert!(app.state().unwrap().entries.is_empty());
}

fn mp3_sample(title: &str) -> Vec<u8> {
    let mut data = Vec::new();
    for (id, value) in [("TIT2", title), ("TPE1", "青木乐团"), ("TALB", "北岸来信")] {
        data.extend(id.as_bytes());
        data.extend(((value.len() + 1) as u32).to_be_bytes());
        data.extend([0, 0, 3]);
        data.extend(value.as_bytes());
    }
    assert!(data.len() < 128);
    let mut out = Vec::from(*b"ID3\x03\x00\x00\x00\x00\x00");
    out.push(data.len() as u8);
    out.extend(data);
    out
}
fn flac_sample() -> Vec<u8> {
    let mut tags = vec![0, 0, 0, 0, 3, 0, 0, 0];
    for v in ["title=海上日落", "artist=青木乐团", "ALBUM=北岸来信"] {
        tags.extend((v.len() as u32).to_le_bytes());
        tags.extend(v.as_bytes())
    }
    let mut data = Vec::from(*b"fLaC");
    data.extend([0x84, 0, 0, tags.len() as u8]);
    data.extend(tags);
    data
}
fn photo_sample(date: &str) -> Vec<u8> {
    let mut tiff = b"II*\0\x08\0\0\0".to_vec();
    tiff.extend([1, 0, 0x69, 0x87, 4, 0, 1, 0, 0, 0, 26, 0, 0, 0, 0, 0, 0, 0]);
    tiff.extend([1, 0, 3, 0x90, 2, 0, 20, 0, 0, 0, 44, 0, 0, 0, 0, 0, 0, 0]);
    tiff.extend(date.as_bytes());
    tiff.push(0);
    let mut photo = vec![255, 216, 255, 225];
    photo.extend(((tiff.len() + 8) as u16).to_be_bytes());
    photo.extend(b"Exif\0\0");
    photo.extend(tiff);
    photo.extend([255, 217]);
    photo
}
#[test]
fn local_media_tags_need_their_own_consent_and_never_automate_a_new_path() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let dl = d.join("下载");
    let photo = photo_sample("2025:10:08 09:33:11");
    for (name, data) in [
        ("001.mp3", mp3_sample("雨后散步")),
        ("002.flac", flac_sample()),
        ("IMG_2491.jpg", photo),
    ] {
        fs::write(dl.join(name), data).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
    });
    assert_eq!(app.scan(0).unwrap().remaining, 1);
    let mut config = app.active.as_ref().unwrap().config.clone();
    with_preferences(&mut config, serde_json::json!({"mediaTags":true}));
    let trial = app.trial(config.clone(), 3).unwrap();
    let track = trial.items.iter().find(|i| i.name == "001.mp3").unwrap();
    assert_eq!(track.insight.suggestion, "青木乐团 - 雨后散步.mp3");
    assert!(app
        .scan(0)
        .unwrap()
        .items
        .iter()
        .all(|i| i.insight.title.is_empty()));
    app.activate(config, &trial.token, &[true; 6]).unwrap();
    let scan = app.scan(12).unwrap();
    let expected = [
        (
            "001.mp3",
            r"音乐\专辑\青木乐团\北岸来信\青木乐团 - 雨后散步.mp3",
        ),
        (
            "002.flac",
            r"音乐\专辑\青木乐团\北岸来信\青木乐团 - 海上日落.flac",
        ),
        (
            "IMG_2491.jpg",
            r"图片\拍摄照片\2025\10\2025-10-08_09-33-11.jpg",
        ),
    ];
    for (name, dest) in expected {
        let item = scan.items.iter().find(|i| i.name == name).unwrap();
        assert_eq!(item.to, Some(d.join(dest)), "{item:?}");
        assert!(!item.automatic && !item.group.is_empty());
        assert!(dl.join(name).exists());
    }
    let ids = scan.items.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
    assert_eq!(app.commit(&ids, false).unwrap().done, 3);
    for (_, dest) in expected {
        assert!(d.join(dest).is_file());
    }
    let undo = app
        .state()
        .unwrap()
        .entries
        .into_iter()
        .map(|i| i.id)
        .collect::<Vec<_>>();
    assert_eq!(app.undo(&undo).unwrap().done, 3);
    assert_eq!(
        fs::read(dl.join("001.mp3")).unwrap(),
        mp3_sample("雨后散步")
    );
}

#[test]
fn malformed_or_private_media_tags_are_not_advice() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let samples = [
        ("001.mp3", mp3_sample("手机号码13800138000")),
        ("002.mp3", mp3_sample("../../outside")),
        ("003.mp3", b"ID3\x03\x00\x00\x7f\x7f\x7f\x7f".to_vec()),
        ("IMG_9012.jpg", photo_sample("2025:02:29 08:00:00")),
        ("IMG_9013.jpg", photo_sample("2024:12:15 52:00:00")),
    ];
    for (name, data) in samples {
        fs::write(d.join("下载").join(name), data).unwrap();
    }
    start(&mut app, |c| {
        c.read_content = true;
        c.smart_names = true;
        with_preferences(c, serde_json::json!({"mediaTags":true}));
    });
    let scan = app.scan(10).unwrap();
    for i in scan.items {
        assert!(
            i.insight.suggestion.is_empty() && i.group.is_empty(),
            "{i:?}"
        );
    }
}

#[test]
fn recheck_interruption_only_updates_the_log_when_one_original_is_located() {
    for restore in [false, true] {
        let tmp = tempdir().unwrap();
        let d = tmp.path();
        let mut app = app_at(d);
        let src = d.join("下载\\原始记录.txt");
        fs::write(&src, "original").unwrap();
        start(&mut app, |_| {});
        let i = app.scan(0).unwrap().items.remove(0);
        let dest = i.to.unwrap();
        assert_eq!(app.commit(&[i.id], false).unwrap().done, 1);
        let mut rec = app.db.records(false).unwrap().remove(0);
        let id = rec.entry.id.clone();
        assert!(app.recheck(&id).is_err());
        rec.entry.status = "prepared".into();
        app.db.save(&rec).unwrap();
        drop(app);
        fs::write(&src, "unrelated").unwrap();
        let mut app = app_at(d);
        assert!(app.paused);
        assert_eq!(app.recheck(&id).unwrap().status, "conflict");
        assert_eq!(fs::read_to_string(&src).unwrap(), "unrelated");
        assert_eq!(fs::read_to_string(&dest).unwrap(), "original");
        fs::rename(&src, d.join("无关.txt")).unwrap();
        if restore {
            fs::rename(&dest, &src).unwrap();
        }
        assert_eq!(
            app.recheck(&id).unwrap().status,
            if restore { "undone" } else { "moved" }
        );
        assert_eq!(dest.exists(), !restore);
        assert_eq!(src.exists(), restore);
        assert!(app.paused);
        assert!(app.recheck(&id).is_err());
        drop(app);
        let mut app = app_at(d);
        assert!(app.paused);
        assert!(app.state().unwrap().notices.is_empty());
        if !restore {
            assert_eq!(app.undo(&[id]).unwrap().done, 1);
        }
        assert_eq!(fs::read_to_string(&src).unwrap(), "original");
        assert_eq!(fs::read_to_string(d.join("无关.txt")).unwrap(), "unrelated");
    }
}

#[test]
fn extraction_warning_survives_refresh_rescan_and_restart() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    start(&mut app, |c| {
        c.read_content = true;
        c.keep_index = true;
    });
    let t = now();
    for i in 0..8 {
        fs::write(
            d.join(format!("下载\\{i:03}.txt")),
            format!("天枢工程第{i}期技术合同"),
        )
        .unwrap();
    }
    std::thread::sleep(std::time::Duration::from_millis(240));
    app.tick(t).unwrap();
    app.tick(t + 15000).unwrap();
    let check = |items: Vec<Item>| {
        assert_eq!(items.len(), 8);
        for i in items {
            assert!(
                i.insight.conflict
                    && !i.automatic
                    && i.insight.title.is_empty()
                    && i.group.is_empty(),
                "{i:?}"
            );
        }
    };
    check(app.state().unwrap().inbox);
    app.refresh_inbox(24).unwrap();
    check(app.state().unwrap().inbox);
    check(app.scan(24).unwrap().items);
    drop(app);
    let mut app = app_at(d);
    check(app.state().unwrap().inbox);
    let scan = app.scan(24).unwrap();
    assert_eq!(scan.remaining, 0);
    check(scan.items);
    assert!(app.state().unwrap().entries.is_empty());
}

#[test]
fn hold_with_a_stale_selection_does_not_partially_change_preferences() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    fs::write(d.join("下载\\预览.txt"), "test").unwrap();
    start(&mut app, |_| {});
    let item = app.scan(0).unwrap().items.remove(0);
    assert!(app.keep(&[item.id, "expired".into()], true).is_err());
    assert!(app.db.holds().unwrap().is_empty());
    assert_ne!(app.scan(0).unwrap().items[0].state, State::Held);
}

#[test]
fn failed_final_journal_write_stops_the_batch_and_reconciles_after_restart() {
    for undo in [false, true] {
        let tmp = tempdir().unwrap();
        let d = tmp.path();
        let mut app = app_at(d);
        for n in 0..4 {
            fs::write(
                d.join(format!("下载\\记录{n}.txt")),
                format!("original {n}"),
            )
            .unwrap();
        }
        start(&mut app, |c| {
            c.read_content = false;
        });
        let ids: Vec<_> = app
            .scan(0)
            .unwrap()
            .items
            .into_iter()
            .map(|i| i.id)
            .collect();
        let ids = if undo {
            assert_eq!(app.commit(&ids, false).unwrap().done, 4);
            app.state()
                .unwrap()
                .entries
                .into_iter()
                .map(|e| e.id)
                .collect()
        } else {
            ids
        };
        let fixture = rusqlite::Connection::open(d.join("lab.db")).unwrap();
        let status = if undo { "undone" } else { "moved" };
        fixture.execute_batch(&format!("CREATE TRIGGER fail_finish BEFORE UPDATE ON journal WHEN NEW.status='{status}' BEGIN SELECT RAISE(ABORT,'simulated full disk'); END;")).unwrap();
        let report = if undo {
            app.undo(&ids)
        } else {
            app.commit(&ids, false)
        }
        .unwrap();
        assert_eq!(report.stopped, 3, "{:?}", report.issues);
        assert!(app.paused);
        assert_eq!(app.db.records(true).unwrap().len(), 1);
        assert_eq!(
            fs::read_dir(d.join("下载")).unwrap().count(),
            if undo { 1 } else { 3 }
        );
        fixture.execute_batch("DROP TRIGGER fail_finish").unwrap();
        drop(fixture);
        drop(app);
        let app = app_at(d);
        assert!(app.paused);
        assert!(app.db.records(true).unwrap().is_empty());
        assert_eq!(
            app.state()
                .unwrap()
                .entries
                .iter()
                .filter(|e| e.status == status)
                .count(),
            1
        );
        for n in 0..4 {
            let name = format!("记录{n}.txt");
            let old = d.join("下载").join(&name);
            let new = d.join(r"文档\来自下载").join(&name);
            assert_ne!(old.exists(), new.exists());
            assert_eq!(
                fs::read_to_string(if old.exists() { old } else { new }).unwrap(),
                format!("original {n}")
            );
        }
    }
}

#[test]
fn topic_corpus_covers_names_titles_and_negative_controls() {
    let mut failures = vec![];
    let mut counted = [0; 3];
    for row in include_str!("../fixtures/topics.tsv")
        .lines()
        .filter(|r| !r.starts_with('#'))
    {
        let mut fields = row.split('\t');
        let expected = fields.next().unwrap();
        let name = fields.next().unwrap();
        let reading = fields.next().map(|line| crate::reader::Reading {
            text: line.to_owned(),
            source: "合成标题".into(),
            uncertain: false,
            tone: String::new(),
        });
        assert!(fields.next().is_none());
        let got = crate::recognition::analyze(Path::new(name), reading.as_ref());
        let yes = match expected {
            "-" => {
                counted[0] += 1;
                got.topic.is_empty() && !got.conflict
            }
            "!" => {
                counted[1] += 1;
                got.conflict && got.suggestion.is_empty()
            }
            label => {
                counted[2] += 1;
                !got.conflict && got.topic == label
            }
        };
        if !yes {
            failures.push(format!(
                "{name} → {} ({}, conflict={}) expected {expected}",
                got.topic, got.evidence, got.conflict
            ));
        }
    }
    assert_eq!(counted, [32, 8, 80]);
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

#[test]
fn preview_text_encodings_and_limits() {
    use crate::reader::{preview_decode, PREVIEW_TEXT_LIMIT};
    let sample = "预览标题\n第二行，UTF-8 文本";
    let r = preview_decode("txt", sample.as_bytes(), false).unwrap();
    assert_eq!(r.kind, "text");
    assert_eq!(r.encoding, "UTF-8");
    assert_eq!(r.text, sample);
    assert!(!r.truncated);
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(sample.as_bytes());
    let r = preview_decode("txt", &bom, false).unwrap();
    assert_eq!(r.encoding, "UTF-8");
    assert_eq!(r.text, sample);
    assert!(!r.text.starts_with('\u{feff}'));
    let mut le = vec![0xFF, 0xFE];
    for unit in sample.encode_utf16() {
        le.extend_from_slice(&unit.to_le_bytes());
    }
    let r = preview_decode("txt", &le, false).unwrap();
    assert_eq!(r.encoding, "UTF-16LE");
    assert_eq!(r.text, sample);
    let mut be = vec![0xFE, 0xFF];
    for unit in sample.encode_utf16() {
        be.extend_from_slice(&unit.to_be_bytes());
    }
    let r = preview_decode("txt", &be, false).unwrap();
    assert_eq!(r.encoding, "UTF-16BE");
    assert_eq!(r.text, sample);
    let gbk_text = "中文编码测试：拾序只读预览";
    let (gbk, _, _) = encoding_rs::GBK.encode(gbk_text);
    let r = preview_decode("txt", &gbk, false).unwrap();
    assert_eq!(r.encoding, "GBK");
    assert_eq!(r.text, gbk_text);
    let long = "A".repeat(PREVIEW_TEXT_LIMIT + 100);
    let r = preview_decode("txt", long.as_bytes(), true).unwrap();
    assert!(r.truncated);
    assert_eq!(r.text.len(), PREVIEW_TEXT_LIMIT);
    assert_eq!(r.limit, PREVIEW_TEXT_LIMIT);
    assert!(preview_decode("txt", b"abc\0def", false).is_err());
    for ext in ["docx", "webp", "heic"] {
        let unsupported = preview_decode(ext, b"bytes", false)
            .unwrap_err()
            .to_string();
        assert!(unsupported.contains("暂不支持"), "{ext}: {unsupported}");
    }
}

#[test]
fn preview_images_are_bounded_and_explain_failures() {
    use crate::reader::preview_decode;
    let png = preview_decode("png", include_bytes!("../fixtures/preview-wide.png"), false).unwrap();
    assert_eq!(png.kind, "image");
    assert_eq!((png.width, png.height), (1280, 720));
    assert_eq!(png.mime, "image/png");
    assert!(png.data.starts_with("iVBORw0KGgo"));
    let jpg = preview_decode(
        "jpg",
        include_bytes!("../fixtures/preview-photo.jpg"),
        false,
    )
    .unwrap();
    assert_eq!((jpg.width, jpg.height), (1280, 960));
    let small = preview_decode("png", include_bytes!("../fixtures/linear.png"), false).unwrap();
    assert_eq!((small.width, small.height), (1200, 700));
    let huge = preview_decode("png", include_bytes!("../fixtures/preview-huge.png"), false)
        .unwrap_err()
        .to_string();
    assert!(huge.contains("像素预算"), "{huge}");
    let bad = preview_decode("png", b"not an image", false)
        .unwrap_err()
        .to_string();
    assert!(bad.contains("损坏") || bad.contains("不受支持"), "{bad}");
}

fn png_size_from_base64(data: &str) -> (u32, u32) {
    fn val(c: u8) -> u32 {
        match c {
            b'A'..=b'Z' => (c - b'A') as u32,
            b'a'..=b'z' => (c - b'a') as u32 + 26,
            b'0'..=b'9' => (c - b'0') as u32 + 52,
            b'+' => 62,
            b'/' => 63,
            _ => 0,
        }
    }
    let bytes = data.as_bytes();
    let mut out = Vec::with_capacity(24);
    for i in (0..32).step_by(4) {
        let (a, b, c, d) = (
            val(bytes[i]),
            val(bytes[i + 1]),
            val(bytes[i + 2]),
            val(bytes[i + 3]),
        );
        out.push(((a << 2) | (b >> 4)) as u8);
        out.push(((b << 4) | (c >> 2)) as u8);
        out.push(((c << 6) | d) as u8);
    }
    assert_eq!(out[..8], [0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert_eq!(&out[12..16], b"IHDR");
    (
        u32::from_be_bytes(out[16..20].try_into().unwrap()),
        u32::from_be_bytes(out[20..24].try_into().unwrap()),
    )
}

#[test]
fn preview_pdf_renders_only_first_page_and_handles_encryption_and_damage() {
    use crate::reader::preview_decode;
    let single = preview_decode("pdf", include_bytes!("../fixtures/linear.pdf"), false).unwrap();
    assert_eq!(single.kind, "pdf");
    assert_eq!(single.pages, 1);
    assert!(single.width <= 1280 && single.height <= 1280);
    assert!(single.data.starts_with("iVBORw0KGgo"));
    assert_eq!(
        (single.width, single.height),
        png_size_from_base64(&single.data)
    );
    let two = preview_decode(
        "pdf",
        include_bytes!("../fixtures/preview-two-pages.pdf"),
        false,
    )
    .unwrap();
    assert_eq!(two.pages, 2);
    // Page 1 is 400x533 DIP at 100%; page 2 is 800x267 DIP.
    assert_eq!((two.width, two.height), (400, 533));
    assert_eq!((two.width, two.height), png_size_from_base64(&two.data));
    let enc = preview_decode(
        "pdf",
        include_bytes!("../fixtures/preview-encrypted.pdf"),
        false,
    )
    .unwrap_err()
    .to_string();
    assert!(enc.contains("已加密"), "{enc}");
    let wrong = preview_decode("pdf", b"plain text", false)
        .unwrap_err()
        .to_string();
    assert!(wrong.contains("PDF 扩展名不符"), "{wrong}");
    let bad = preview_decode("pdf", b"%PDF-1.4\nnot a pdf body", false)
        .unwrap_err()
        .to_string();
    assert!(bad.contains("损坏") || bad.contains("无法"), "{bad}");
}

#[test]
fn preview_pipe_times_out_with_a_clear_reason() {
    // Use the Windows ping by absolute path: development PATHs may shadow
    // ping with a BusyBox build that rejects -n.
    let mut cmd = std::process::Command::new(
        Path::new(&std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
            .join(r"System32\ping.exe"),
    );
    cmd.args(["-n", "6", "127.0.0.1"]);
    let start = std::time::Instant::now();
    let err = crate::reader::pipe_with_timeout(
        cmd,
        vec![],
        1024,
        std::time::Duration::from_millis(250),
        None,
        "预览已取消（测试），原件未动，结果已丢弃",
        "预览读取超时（测试），原件未动，结果已丢弃",
        "本机预览未完成",
    )
    .unwrap_err()
    .to_string();
    assert!(err.contains("超时"), "{err}");
    assert!(start.elapsed() < std::time::Duration::from_secs(5));
}

#[test]
fn preview_guards_permissions_identity_version_and_switching() {
    use crate::reader::{Preview, PREVIEW_TEXT_LIMIT};
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    let note = source.join("笔记.txt");
    let second = source.join("另一份.txt");
    let photo = source.join("旅行相册.jpg");
    let companion = source.join("旅行相册.xmp");
    let docx = source.join("说明.docx");
    let big = source.join("超大.pdf");
    fs::write(&note, "预览内容：UTF-8 文本").unwrap();
    fs::write(&second, "另一份文件的内容").unwrap();
    fs::write(&photo, include_bytes!("../fixtures/preview-photo.jpg")).unwrap();
    fs::write(&companion, "xmp").unwrap();
    fs::write(&docx, b"PK not a preview format").unwrap();
    fs::write(source.join("图片.webp"), b"RIFF....WEBP").unwrap();
    fs::write(source.join("图片.heic"), b"ftypheic").unwrap();
    fs::File::create(&big)
        .unwrap()
        .set_len(24 * 1024 * 1024 + 1)
        .unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let find = |name: &str| scan.items.iter().find(|i| i.name == name).unwrap().clone();
    let a = find("笔记.txt");
    let b = find("另一份.txt");
    let original_stamp = stamp(&note).unwrap();
    let entries_before = app.state().unwrap().entries.len();
    let before = app.state().unwrap().preview_reads;
    assert_eq!(before, 0);
    assert!(!a.preview_version.is_empty());
    // First read succeeds, returns only content and does not move or index.
    let job = app.preview_begin(&a.id, &a.preview_version).unwrap();
    let result = app
        .preview_finish(&job, crate::reader::preview(&job.path, &job.stamp, None))
        .unwrap();
    assert_eq!(result.kind, "text");
    assert!(result.text.contains("预览内容"));
    assert_eq!(app.state().unwrap().preview_reads, 1);
    assert_eq!(app.state().unwrap().entries.len(), entries_before);
    assert_eq!(app.index_progress().phase, "idle");
    assert_eq!(stamp(&note).unwrap(), original_stamp);
    assert_eq!(fs::read_to_string(&note).unwrap(), "预览内容：UTF-8 文本");
    assert!(app.preview_active());
    app.preview_release(&a.id, &a.preview_version);
    assert!(!app.preview_active());
    // Fast switching: a late result of the previous file is discarded.
    let job_a = app.preview_begin(&a.id, &a.preview_version).unwrap();
    let job_b = app.preview_begin(&b.id, &b.preview_version).unwrap();
    let late = app.preview_finish(
        &job_a,
        Ok(Preview {
            kind: "text".into(),
            text: "旧文件内容".into(),
            encoding: "UTF-8".into(),
            ..Default::default()
        }),
    );
    assert!(late.is_err(), "late result must be discarded");
    assert!(late.unwrap_err().to_string().contains("丢弃"));
    assert!(app.preview_active());
    let fresh = app
        .preview_finish(
            &job_b,
            crate::reader::preview(&job_b.path, &job_b.stamp, None),
        )
        .unwrap();
    assert!(fresh.text.contains("另一份文件"));
    app.preview_release(&a.id, &a.preview_version);
    assert!(
        app.preview_active(),
        "stale release must not clear a newer preview"
    );
    app.preview_release(&b.id, &b.preview_version);
    assert!(!app.preview_active());
    let reads = app.state().unwrap().preview_reads;
    // Protected objects, unsupported formats and oversized files never read.
    let protected = find("旅行相册.jpg");
    assert_eq!(protected.state, State::Protected);
    let err = app
        .preview_begin(&protected.id, &protected.preview_version)
        .unwrap_err()
        .to_string();
    assert!(err.contains("受保护"), "{err}");
    let unsupported = app
        .preview_begin(&find("说明.docx").id, &find("说明.docx").preview_version)
        .unwrap_err()
        .to_string();
    assert!(unsupported.contains("暂不支持"), "{unsupported}");
    let webp = app
        .preview_begin(&find("图片.webp").id, &find("图片.webp").preview_version)
        .unwrap_err()
        .to_string();
    assert!(webp.contains("暂不支持"), "{webp}");
    let heic = app
        .preview_begin(&find("图片.heic").id, &find("图片.heic").preview_version)
        .unwrap_err()
        .to_string();
    assert!(heic.contains("暂不支持"), "{heic}");
    // Stale version and stale plan are rejected without a read.
    let stale = app
        .preview_begin(&a.id, "old-version")
        .unwrap_err()
        .to_string();
    assert!(stale.contains("更新"), "{stale}");
    assert_eq!(app.state().unwrap().preview_reads, reads);
    // Oversized input is a read-stage failure: it is explained and counted
    // as a preview read attempt with no residual lease.
    let big = find("超大.pdf");
    let big_job = app.preview_begin(&big.id, &big.preview_version).unwrap();
    assert_eq!(app.state().unwrap().preview_reads, reads + 1);
    let big_err = app
        .preview_finish(
            &big_job,
            crate::reader::preview(&big_job.path, &big_job.stamp, None),
        )
        .unwrap_err()
        .to_string();
    assert!(big_err.contains("24 MiB"), "{big_err}");
    assert!(!app.preview_active());
    let reads = app.state().unwrap().preview_reads;
    // Replaced file identity is rejected before any read.
    fs::write(&note, "已经被替换成不同长度的内容").unwrap();
    let changed = app
        .preview_begin(&a.id, &a.preview_version)
        .unwrap_err()
        .to_string();
    assert!(
        changed.contains("身份已变化") || changed.contains("变化"),
        "{changed}"
    );
    assert_eq!(app.state().unwrap().preview_reads, reads);
    // Plan update invalidates an existing lease and old version.
    let scan = app.scan(0).unwrap();
    let a = scan
        .items
        .iter()
        .find(|i| i.name == "笔记.txt")
        .unwrap()
        .clone();
    let job = app.preview_begin(&a.id, &a.preview_version).unwrap();
    let _ = app
        .preview_finish(&job, crate::reader::preview(&job.path, &job.stamp, None))
        .unwrap();
    assert!(app.preview_active());
    app.pause(true).unwrap();
    assert!(!app.preview_active());
    let stale = app
        .preview_begin(&a.id, &a.preview_version)
        .unwrap_err()
        .to_string();
    assert!(stale.contains("更新"), "{stale}");
    // Closed read permission and rule mode refuse before reading.
    app.pause(false).unwrap();
    start(&mut app, |c| c.read_content = false);
    let scan = app.scan(0).unwrap();
    let n = scan.items.iter().find(|i| i.name == "另一份.txt").unwrap();
    let closed = app
        .preview_begin(&n.id, &n.preview_version)
        .unwrap_err()
        .to_string();
    assert!(closed.contains("内容读取已关闭"), "{closed}");
    let reads = app.state().unwrap().preview_reads;
    start(&mut app, |c| {
        c.read_content = true;
        c.mode = Mode::Rules;
    });
    let scan = app.scan(0).unwrap();
    let n = scan.items.iter().find(|i| i.name == "另一份.txt").unwrap();
    let rules = app
        .preview_begin(&n.id, &n.preview_version)
        .unwrap_err()
        .to_string();
    assert!(rules.contains("规则"), "{rules}");
    assert_eq!(app.state().unwrap().preview_reads, reads);
    // Long TXT is bounded to 32 KiB and reports truncation.
    let long = "长".repeat(PREVIEW_TEXT_LIMIT / 3 + 500);
    fs::write(&second, &long).unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let n = scan.items.iter().find(|i| i.name == "另一份.txt").unwrap();
    let job = app.preview_begin(&n.id, &n.preview_version).unwrap();
    let result = app
        .preview_finish(&job, crate::reader::preview(&job.path, &job.stamp, None))
        .unwrap();
    assert!(result.truncated);
    assert!(result.text.len() <= PREVIEW_TEXT_LIMIT);
    assert_eq!(result.limit, PREVIEW_TEXT_LIMIT);
    // Encrypted, damaged and timed-out reads fail with explanations and no
    // residual preview lease.
    for (name, bytes, needle) in [
        (
            "加密.pdf",
            include_bytes!("../fixtures/preview-encrypted.pdf").to_vec(),
            "已加密",
        ),
        ("损坏.pdf", b"%PDF-1.4\nbroken".to_vec(), "损坏"),
    ] {
        fs::write(source.join(name), bytes).unwrap();
        let scan = app.scan(0).unwrap();
        let item = scan.items.iter().find(|i| i.name == name).unwrap().clone();
        let job = app.preview_begin(&item.id, &item.preview_version).unwrap();
        let outcome = crate::reader::preview(&job.path, &job.stamp, None);
        let err = app.preview_finish(&job, outcome).unwrap_err().to_string();
        assert!(err.contains(needle), "{name}: {err}");
        assert!(!app.preview_active());
    }
}

#[test]
fn preview_customize_updates_only_the_changed_item_version() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    fs::write(source.join("甲.txt"), "甲文件内容").unwrap();
    fs::write(source.join("乙.txt"), "乙文件内容").unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let a = scan
        .items
        .iter()
        .find(|i| i.name == "甲.txt")
        .unwrap()
        .clone();
    let b = scan
        .items
        .iter()
        .find(|i| i.name == "乙.txt")
        .unwrap()
        .clone();
    assert_ne!(a.preview_version, b.preview_version);
    let reads0 = app.state().unwrap().preview_reads;
    // A preview is in flight when A's plan is edited.
    let job_a_old = app.preview_begin(&a.id, &a.preview_version).unwrap();
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 1);
    let mut edit = Choice::original(a.id.clone());
    edit.custom_name = Some("甲_改名.txt".into());
    let a2 = app.customize(&edit).unwrap();
    assert_ne!(a2.id, a.id);
    assert_ne!(a2.preview_version, a.preview_version);
    assert!(!a2.preview_version.is_empty());
    assert_eq!(
        app.state().unwrap().preview_reads,
        reads0 + 1,
        "customize itself must not read content"
    );
    // The old A in-flight result is discarded even if supplied as success.
    let late = app.preview_finish(
        &job_a_old,
        Ok(crate::reader::Preview {
            kind: "text".into(),
            text: "旧甲内容".into(),
            encoding: "UTF-8".into(),
            ..Default::default()
        }),
    );
    assert!(late.is_err());
    assert!(late.unwrap_err().to_string().contains("丢弃"));
    assert!(!app.preview_active());
    // Retired A id/version is refused without a read.
    let old = app
        .preview_begin(&a.id, &a.preview_version)
        .unwrap_err()
        .to_string();
    assert!(
        old.contains("不在当前清单") || old.contains("失效"),
        "{old}"
    );
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 1);
    // B keeps its original version and previews successfully.
    assert_eq!(
        app.plans.get(&b.id).unwrap().item.preview_version,
        b.preview_version
    );
    let job_b = app.preview_begin(&b.id, &b.preview_version).unwrap();
    let b_result = app
        .preview_finish(
            &job_b,
            crate::reader::preview(&job_b.path, &job_b.stamp, None),
        )
        .unwrap();
    assert!(b_result.text.contains("乙文件内容"));
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 2);
    assert!(app.preview_active());
    app.preview_release(&b.id, &b.preview_version);
    // The updated A version previews the same original file.
    let job_a2 = app.preview_begin(&a2.id, &a2.preview_version).unwrap();
    let a2_result = app
        .preview_finish(
            &job_a2,
            crate::reader::preview(&job_a2.path, &job_a2.stamp, None),
        )
        .unwrap();
    assert!(a2_result.text.contains("甲文件内容"));
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 3);
    // Editing A again while B has an in-flight preview does not discard B.
    let job_b2 = app.preview_begin(&b.id, &b.preview_version).unwrap();
    let mut edit2 = Choice::original(a2.id.clone());
    edit2.custom_name = Some("甲_再改名.txt".into());
    let a3 = app.customize(&edit2).unwrap();
    assert_ne!(a3.preview_version, a2.preview_version);
    assert!(!app.plans.contains_key(&a2.id));
    assert!(
        app.preview_active(),
        "B lease stays active while A's plan is edited"
    );
    let b2_result = app
        .preview_finish(
            &job_b2,
            crate::reader::preview(&job_b2.path, &job_b2.stamp, None),
        )
        .unwrap();
    assert!(b2_result.text.contains("乙文件内容"));
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 4);
    app.preview_release(&b.id, &b.preview_version);
    assert!(!app.preview_active());
    let retired = app
        .preview_begin(&a2.id, &a2.preview_version)
        .unwrap_err()
        .to_string();
    assert!(
        retired.contains("不在当前清单") || retired.contains("失效"),
        "{retired}"
    );
    let job_a3 = app.preview_begin(&a3.id, &a3.preview_version).unwrap();
    let a3_result = app
        .preview_finish(
            &job_a3,
            crate::reader::preview(&job_a3.path, &job_a3.stamp, None),
        )
        .unwrap();
    assert!(a3_result.text.contains("甲文件内容"));
    assert_eq!(app.state().unwrap().preview_reads, reads0 + 5);
    app.preview_release(&a3.id, &a3.preview_version);
    // Neither file was renamed or moved by preview or customization.
    assert_eq!(
        fs::read_to_string(source.join("甲.txt")).unwrap(),
        "甲文件内容"
    );
    assert_eq!(
        fs::read_to_string(source.join("乙.txt")).unwrap(),
        "乙文件内容"
    );
    assert!(app.state().unwrap().entries.is_empty());
    assert_eq!(app.index_progress().phase, "idle");
}

#[test]
fn preview_pdf_high_dpi_returns_actual_png_pixels_and_bounds() {
    use crate::reader::{preview_decode, preview_pdf_with_scale};
    for (bytes, ratio) in [
        (
            include_bytes!("../fixtures/linear.pdf").as_slice(),
            960.0 / 560.0,
        ),
        (
            include_bytes!("../fixtures/preview-two-pages.pdf").as_slice(),
            400.0 / 533.0,
        ),
    ] {
        let normal = preview_decode("pdf", bytes, false).unwrap();
        let scaled = preview_pdf_with_scale(bytes, 1.5).unwrap();
        for result in [&normal, &scaled] {
            let (pw, ph) = png_size_from_base64(&result.data);
            assert_eq!(
                (result.width, result.height),
                (pw, ph),
                "metadata must match encoded PNG pixels"
            );
            assert!(pw <= 1280 && ph <= 1280, "{pw}x{ph} exceeds bound");
            let actual_ratio = pw as f64 / ph as f64;
            assert!(
                (actual_ratio - ratio).abs() < 0.02,
                "{pw}x{ph} ratio {actual_ratio} != {ratio}"
            );
        }
        assert_eq!(
            (normal.width, normal.height),
            png_size_from_base64(&normal.data)
        );
        assert_eq!(
            (scaled.width, scaled.height),
            png_size_from_base64(&scaled.data)
        );
    }
}

#[test]
fn preview_rechecks_companion_before_read_and_before_delivery() {
    use crate::reader::Preview;
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    let photo_bytes = include_bytes!("../fixtures/preview-photo.jpg");
    fs::write(source.join("photopic.jpg"), photo_bytes).unwrap();
    fs::write(source.join("延迟配图.jpg"), photo_bytes).unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let photo = scan
        .items
        .iter()
        .find(|i| i.name == "photopic.jpg")
        .unwrap()
        .clone();
    let delayed = scan
        .items
        .iter()
        .find(|i| i.name == "延迟配图.jpg")
        .unwrap()
        .clone();
    let reads = app.state().unwrap().preview_reads;
    // Companion appears after the scan but before the user opens preview.
    fs::write(source.join("photopic.xmp"), "<xmp/>").unwrap();
    let err = app
        .preview_begin(&photo.id, &photo.preview_version)
        .unwrap_err()
        .to_string();
    assert!(
        err.contains("找到同名字幕") && err.contains("整套保留原位"),
        "{err}"
    );
    assert_eq!(app.state().unwrap().preview_reads, reads);
    assert!(!app.preview_active());
    // Companion appears while the reader is working: the result is discarded.
    let job = app
        .preview_begin(&delayed.id, &delayed.preview_version)
        .unwrap();
    assert_eq!(app.state().unwrap().preview_reads, reads + 1);
    fs::write(source.join("延迟配图.xmp"), "<xmp/>").unwrap();
    let late = app.preview_finish(
        &job,
        Ok(Preview {
            kind: "image".into(),
            mime: "image/png".into(),
            data: "AAAA".into(),
            width: 1,
            height: 1,
            ..Default::default()
        }),
    );
    let err = late.unwrap_err().to_string();
    assert!(
        err.contains("找到同名字幕") && err.contains("整套保留原位") && err.contains("丢弃"),
        "{err}"
    );
    assert!(!app.preview_active());
    assert_eq!(app.state().unwrap().preview_reads, reads + 1);
    assert_eq!(fs::read(source.join("延迟配图.jpg")).unwrap(), photo_bytes);
    // Reopening after the companion exists is refused before reading again.
    let err = app
        .preview_begin(&delayed.id, &delayed.preview_version)
        .unwrap_err()
        .to_string();
    assert!(err.contains("整套保留原位"), "{err}");
    assert_eq!(app.state().unwrap().preview_reads, reads + 1);
}

#[test]
fn preview_cancel_signals_follow_switch_release_replace_and_invalidate() {
    use std::sync::atomic::Ordering;
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    fs::write(source.join("甲.txt"), "甲文件内容").unwrap();
    fs::write(source.join("乙.txt"), "乙文件内容").unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let a = scan
        .items
        .iter()
        .find(|i| i.name == "甲.txt")
        .unwrap()
        .clone();
    let job1 = app.preview_begin(&a.id, &a.preview_version).unwrap();
    assert!(!job1.cancel.load(Ordering::Acquire));
    // A new request cancels the previous reader task.
    let job2 = app.preview_begin(&a.id, &a.preview_version).unwrap();
    assert!(job1.cancel.load(Ordering::Acquire));
    // Closing releases and cancels the active task.
    app.preview_release(&a.id, &a.preview_version);
    assert!(job2.cancel.load(Ordering::Acquire));
    assert!(!app.preview_active());
    // Whole-list invalidation (pause) cancels too.
    let job3 = app.preview_begin(&a.id, &a.preview_version).unwrap();
    app.pause(true).unwrap();
    assert!(job3.cancel.load(Ordering::Acquire));
    assert!(!app.preview_active());
    app.pause(false).unwrap();
    let scan = app.scan(0).unwrap();
    let a = scan
        .items
        .iter()
        .find(|i| i.name == "甲.txt")
        .unwrap()
        .clone();
    // Replacing one plan cancels its preview task.
    let job4 = app.preview_begin(&a.id, &a.preview_version).unwrap();
    let mut edit = Choice::original(a.id.clone());
    edit.custom_name = Some("甲_新版.txt".into());
    let a2 = app.customize(&edit).unwrap();
    assert!(job4.cancel.load(Ordering::Acquire));
    assert!(!app.preview_active());
    // A late release of the retired item cannot cancel the newer preview.
    let job5 = app.preview_begin(&a2.id, &a2.preview_version).unwrap();
    app.preview_release(&a.id, &a.preview_version);
    assert!(!job5.cancel.load(Ordering::Acquire));
    assert!(app.preview_active());
    app.preview_release(&a2.id, &a2.preview_version);
    assert!(job5.cancel.load(Ordering::Acquire));
    assert!(!app.preview_active());
}

#[test]
fn preview_identity_tracks_path_and_full_stamp() {
    let tmp = tempdir().unwrap();
    let d = tmp.path();
    let mut app = app_at(d);
    let source = d.join("下载");
    fs::write(source.join("笔记.txt"), "第一版内容").unwrap();
    fs::write(source.join("另一份.txt"), "另一份内容").unwrap();
    start(&mut app, |c| c.read_content = true);
    let scan = app.scan(0).unwrap();
    let a = scan
        .items
        .iter()
        .find(|i| i.name == "笔记.txt")
        .unwrap()
        .clone();
    let b = scan
        .items
        .iter()
        .find(|i| i.name == "另一份.txt")
        .unwrap()
        .clone();
    assert!(!a.identity.is_empty() && !b.identity.is_empty());
    assert_ne!(a.identity, b.identity);
    // Unchanged file keeps identity across rescans even with new plan ids.
    let scan = app.scan(0).unwrap();
    let a2 = scan
        .items
        .iter()
        .find(|i| i.name == "笔记.txt")
        .unwrap()
        .clone();
    assert_eq!(a.identity, a2.identity);
    assert_ne!(a.id, a2.id);
    assert_ne!(a.preview_version, a2.preview_version);
    // In-place edit keeps the object id but changes size/modified -> new identity.
    let before = stamp(&source.join("笔记.txt")).unwrap();
    fs::write(source.join("笔记.txt"), "第一版内容，被原地改写变长了").unwrap();
    let after = stamp(&source.join("笔记.txt")).unwrap();
    assert_eq!(before.object, after.object);
    assert_ne!(before, after);
    let scan = app.scan(0).unwrap();
    let a3 = scan.items.iter().find(|i| i.name == "笔记.txt").unwrap();
    assert_ne!(a3.identity, a2.identity);
    // Same-path replacement changes the object id -> new identity.
    let b_before = stamp(&source.join("另一份.txt")).unwrap();
    fs::write(source.join("临时新件.tmp"), "替换后的另一份内容").unwrap();
    fs::rename(source.join("临时新件.tmp"), source.join("另一份.txt")).unwrap();
    let b_after = stamp(&source.join("另一份.txt")).unwrap();
    assert_ne!(b_before.object, b_after.object);
    let scan = app.scan(0).unwrap();
    let b2 = scan.items.iter().find(|i| i.name == "另一份.txt").unwrap();
    assert_ne!(b2.identity, b.identity);
}
