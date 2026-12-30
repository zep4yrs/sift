use super::*;
use std::io::Cursor;
use tempfile::tempdir;

#[test]
fn partial_response_requires_the_requested_range_and_size() {
    assert_eq!(
        http::response_start(206, Some("bytes 128-255/256"), Some(128), 128, 256).unwrap(),
        128
    );
    assert_eq!(
        http::response_start(200, None, Some(256), 128, 256).unwrap(),
        0
    );
    for (status, header, length) in [
        (404, None, None),
        (206, None, Some(128)),
        (206, Some("bytes 0-127/256"), None),
        (206, Some("bytes 128-255/257"), Some(128)),
        (200, None, Some(300)),
        (200, None, Some(5)),
    ] {
        assert!(http::response_start(status, header, length, 128, 256).is_err());
    }
}
#[test]
fn interrupted_download_resumes_exactly_and_retains_no_unverified_install() {
    let d = tempdir().unwrap();
    let p = d.path().join("model.part");
    let job = Installer::default();
    let mut f = partial(&p).unwrap();
    assert!(job
        .copy_payload(&mut f, &mut Cursor::new(b"first"), 0, 11, "cn")
        .is_err());
    assert_eq!(f.metadata().unwrap().len(), 5);
    job.copy_payload(&mut f, &mut Cursor::new(b"second"), 5, 11, "cn")
        .unwrap();
    f.rewind().unwrap();
    let mut data = String::new();
    f.read_to_string(&mut data).unwrap();
    assert_eq!(data, "firstsecond");
    assert!(job
        .copy_payload(&mut f, &mut Cursor::new(b"x"), 0, 0, "cn")
        .is_err());
    job.cancel.store(true, Ordering::Release);
    assert!(job
        .copy_payload(&mut f, &mut Cursor::new(b"data"), 0, 4, "cn")
        .is_err());
    assert!(!destination(d.path()).exists());
}

#[test]
fn stale_archive_and_extra_zip_paths_never_publish_a_pack() {
    let home = tempdir().unwrap();
    let job = Installer::default();
    let path = home.path().join("bad.zip");
    fs::write(&path, b"placeholder").unwrap();
    let result = job.prepare(home.path(), Source::Local, Some(&path));
    assert!(result.is_err());
    assert_eq!(fs::read(path).unwrap(), b"placeholder");
    assert!(!destination(home.path()).exists());
    let mut zip = zip::ZipWriter::new(Cursor::new(vec![]));
    zip.start_file(
        "Sift-GLM-OCR/../outside.txt",
        zip::write::SimpleFileOptions::default(),
    )
    .unwrap();
    zip.write_all(b"no").unwrap();
    let bytes = zip.finish().unwrap().into_inner();
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    assert!(approved_members(&mut zip).is_err());
    assert!(!home.path().join("outside.txt").exists());
}

#[test]
fn existing_files_and_hardlinked_partials_are_never_overwritten() {
    let d = tempdir().unwrap();
    let old = d.path().join("personal.txt");
    fs::write(&old, b"personal").unwrap();
    let link = d.path().join("part");
    fs::hard_link(&old, &link).unwrap();
    assert!(partial(&link).is_err());
    assert_eq!(fs::read(&old).unwrap(), b"personal");
    let dir = destination(d.path());
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("keep.md"), b"keep").unwrap();
    let job = Installer::default();
    assert!(job.prepare(d.path(), Source::Local, Some(&old)).is_err());
    assert_eq!(fs::read(dir.join("keep.md")).unwrap(), b"keep");
}

#[test]
fn model_sources_are_fixed_and_metadata_never_contains_user_data() {
    assert!(serde_json::from_str::<Source>("\"https://example.test/archive.zip\"").is_err());
    let (host, path) = Source::Cnb.route().unwrap();
    assert_eq!(host, "cnb.cool");
    assert!(path.starts_with("/feng-qiao/sift/-/releases/download/v1.0.0/"));
    assert_eq!(Source::Github.route().unwrap().0, "github.com");
    assert!(Source::Local.route().is_none());
    let job = Installer::default();
    job.begin().unwrap();
    assert!(job.begin().is_err());
    assert!(job.status().busy);
}

#[test]
fn only_the_pinned_cache_can_be_discarded_and_session_resumes_after_restart() {
    let d = tempdir().unwrap();
    let _pins = pin_storage(d.path()).unwrap();
    let p = cache(d.path());
    let other = p.with_file_name("保留.zip");
    fs::write(&other, b"other").unwrap();
    fs::write(&p, b"12345").unwrap();
    let job = Installer::new(d.path());
    assert_eq!(job.status().cached, 5);
    job.clear(d.path()).unwrap();
    assert!(!p.exists());
    assert_eq!(fs::read(other).unwrap(), b"other");
    assert_eq!(job.status().cached, 0);
}

#[test]
fn invalid_zip_must_never_be_registered_or_delete_the_original() {
    let d = tempdir().unwrap();
    let job = Installer::new(d.path());
    let path = d.path().join("unrelated.zip");
    fs::write(&path, b"test").unwrap();
    assert!(job
        .install(d.path(), Source::Local, Some(&path), |_| panic!(
            "registered an invalid model"
        ))
        .is_err());
    assert_eq!(job.status().phase, "error");
    assert!(!job.status().busy);
    assert_eq!(fs::read(path).unwrap(), b"test");
}

#[test]
#[ignore = "Needs SIFT_MODEL_ZIP, a real signed-off archive and ~1.5 GB of scratch space"]
fn real_offline_archive_roundtrip() {
    let d = tempdir().unwrap();
    let model = PathBuf::from(std::env::var_os("SIFT_MODEL_ZIP").unwrap());
    let job = Installer::new(d.path());
    let mut registered = None;
    job.install(d.path(), Source::Local, Some(&model), |p| {
        registered = Some(p.to_owned());
        Ok(())
    })
    .unwrap();
    assert_eq!(job.status().phase, "ready");
    assert_eq!(registered, Some(destination(d.path())));
    assert!(model.is_file());
    assert!(destination(d.path()).join("sift-vision.exe").is_file());
    // A repeated request reuses the verified local pack without making a network request.
    job.install(d.path(), Source::Auto, None, |_| Ok(()))
        .unwrap();
    assert_eq!(job.status().source, "本机已安装");
}

#[test]
#[ignore = "Live HTTPS, reads only an archive header on each public mirror"]
fn public_mirrors_support_verified_ranges() {
    for mirror in [Source::Cnb, Source::Github] {
        let (host, path) = mirror.route().unwrap();
        let legacy = std::env::var_os("SIFT_CHECK_LEGACY_MIRRORS").is_some();
        let (path, total) = if legacy {
            (path.replace("1.0.0", "0.1.1"), LEGACY_LENGTH)
        } else {
            (path.to_owned(), LENGTH)
        };
        let mut response =
            http::Response::get(host, &path, 1, total).unwrap_or_else(|e| panic!("{host} · {e:#}"));
        let mut signature = [0; 3];
        response.read_exact(&mut signature).unwrap();
        assert_eq!(
            &signature,
            if response.start == 0 {
                b"PK\x03"
            } else {
                b"K\x03\x04"
            }
        );
        println!("{host} accepted offset {}", response.start);
    }
}

#[test]
#[ignore = "After publication only. Downloads a real model into a disposable profile."]
fn live_install_from_release() {
    let d = tempdir().unwrap();
    let job = Installer::new(d.path());
    let mirror = match std::env::var("SIFT_INSTALL_SOURCE").as_deref() {
        Ok("github") => Source::Github,
        Ok("cnb") => Source::Cnb,
        _ => Source::Auto,
    };
    job.install(d.path(), mirror, None, |p| {
        assert_eq!(p, destination(d.path()));
        Ok(())
    })
    .unwrap();
    assert_eq!(job.status().phase, "ready");
    assert!(!cache(d.path()).exists());
}
