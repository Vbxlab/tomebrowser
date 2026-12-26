use tomebrowser::metadata::epubfix;

#[test]
fn check_and_fix_bancaud_copy() {
    let p = std::path::Path::new("/tmp/keep/Bancaud, Florence - Le Journal de Franz Kafka (CNRS) (2013).epub");
    if !p.exists() { return; } // copie de test absente
    let issues = epubfix::check_epub(p).unwrap();
    assert!(!issues.is_empty(), "doit détecter le défaut");
    assert!(issues.iter().any(|i| i.entry == "xhtml/front.xhtml"));
    let tmp = std::path::Path::new("/tmp/fixtest.epub");
    std::fs::copy(p, tmp).unwrap();
    let bak = std::path::Path::new("/tmp/fixbak");
    std::fs::create_dir_all(bak).unwrap();
    let (fixed, remaining) = epubfix::fix_epub(tmp, std::path::Path::new("/"), bak).unwrap();
    assert!(fixed > 0, "doit réparer");
    // front.xhtml réparé
    let after = epubfix::check_epub(tmp).unwrap();
    let _ = remaining;
    assert!(!after.iter().any(|i| i.entry == "xhtml/front.xhtml"), "front.xhtml réparé, restant: {:?}", after);
    assert!(zipfile_ok(tmp));
    std::fs::remove_file(tmp).ok();
}

fn zipfile_ok(p: &std::path::Path) -> bool {
    zip::ZipArchive::new(std::fs::File::open(p).unwrap()).is_ok()
}
