use super::opf::*;
use super::*;
use std::io::Write;
use zip::write::SimpleFileOptions;

fn build_sample_epub() -> Vec<u8> {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();

        zip.start_file("META-INF/container.xml", opts)
            .expect("start");
        zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

        zip.start_file("OEBPS/content.opf", opts).expect("start");
        zip.write_all(
                br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>The Art of Systems</dc:title>
                    <dc:creator>Ada Lovelace</dc:creator>
                    <dc:language>en</dc:language>
                    <dc:identifier>urn:isbn:978-0-13-110362-7</dc:identifier>
                  </metadata>
                  <manifest>
                    <item id="cov" href="cover.png" media-type="image/png" properties="cover-image"/>
                    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
            )
            .expect("write");

        zip.start_file("OEBPS/cover.png", opts).expect("start");
        zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

        zip.start_file("OEBPS/ch1.xhtml", opts).expect("start");
        zip.write_all(
                br#"<html xmlns="http://www.w3.org/1999/xhtml">
                  <body><style>body{color:red}</style><h1>Chapter 1</h1><p>Hello EPUB world.</p></body>
                </html>"#,
            )
            .expect("write");

        zip.finish().expect("finish");
    }
    cursor.into_inner()
}

#[test]
fn extracts_metadata_cover_and_chapter_text() {
    let epub = build_sample_epub();
    let extracted = extract_epub(&epub).expect("extract");
    assert_eq!(
        extracted.metadata.title.as_deref(),
        Some("The Art of Systems")
    );
    assert_eq!(extracted.metadata.author.as_deref(), Some("Ada Lovelace"));
    assert_eq!(extracted.metadata.isbn.as_deref(), Some("9780131103627"));
    assert_eq!(extracted.chapter_count, 1);
    assert!(extracted.text.contains("Hello EPUB world."));
    assert!(!extracted.text.contains("color:red"));
    let cover = extracted.cover.expect("cover");
    assert_eq!(cover.mime_type, "image/png");
    assert_eq!(cover.bytes, vec![0x89, b'P', b'N', b'G']);
}

#[test]
fn rejects_path_traversal_in_archive_paths() {
    assert!(matches!(
        sanitize_archive_path("../etc/passwd"),
        Err(EpubError::UnsafePath(_))
    ));
}

#[test]
fn percent_decodes_manifest_hrefs_and_normalizes_windows_backslashes() {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();

        zip.start_file("META-INF/container.xml", opts)
            .expect("start");
        zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS\content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

        zip.start_file("OEBPS/content.opf", opts).expect("start");
        zip.write_all(
                br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="3.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>Encoded Hrefs</dc:title>
                  </metadata>
                  <manifest>
                    <item id="cov" href="images\cover%20art.png" media-type="image/png" properties="cover-image"/>
                    <item id="ch1" href="text\Chapter%201.xhtml#start" media-type="application/xhtml+xml"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
            )
            .expect("write");

        zip.start_file("OEBPS/images/cover art.png", opts)
            .expect("start");
        zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

        zip.start_file("OEBPS/text/Chapter 1.xhtml", opts)
            .expect("start");
        zip.write_all(b"<html><body><p>Decoded chapter content.</p></body></html>")
            .expect("write");

        zip.finish().expect("finish");
    }

    let extracted = extract_epub(&cursor.into_inner()).expect("extract");
    assert_eq!(extracted.chapter_count, 1);
    assert!(extracted.text.contains("Decoded chapter content."));
    let cover = extracted.cover.expect("cover");
    assert_eq!(cover.bytes, vec![0x89, b'P', b'N', b'G']);

    // Traversal via backslashes or percent-encoding must still be rejected.
    for unsafe_path in [
        r"..\etc\passwd",
        "%2e%2e/etc/passwd",
        r"OEBPS\%2e%2e\%2e%2e\secret.txt",
    ] {
        assert!(
            matches!(
                sanitize_archive_path(unsafe_path),
                Err(EpubError::UnsafePath(_))
            ),
            "path={unsafe_path}"
        );
    }
}

#[test]
fn falls_back_to_first_manifest_image_when_cover_metadata_is_absent() {
    let mut cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut cursor);
        let opts = SimpleFileOptions::default();

        zip.start_file("META-INF/container.xml", opts)
            .expect("start");
        zip.write_all(
                br#"<?xml version="1.0"?>
                <container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
                  <rootfiles>
                    <rootfile full-path="OEBPS/content.opf" media-type="application/oebps-package+xml"/>
                  </rootfiles>
                </container>"#,
            )
            .expect("write");

        zip.start_file("OEBPS/content.opf", opts).expect("start");
        zip.write_all(
            br#"<?xml version="1.0"?>
                <package xmlns="http://www.idpf.org/2007/opf" version="2.0">
                  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
                    <dc:title>No Cover Meta</dc:title>
                  </metadata>
                  <manifest>
                    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                    <item id="first-img" href="images/first.jpg" media-type="image/jpeg"/>
                    <item id="second-img" href="images/second.png" media-type="image/png"/>
                  </manifest>
                  <spine>
                    <itemref idref="ch1"/>
                  </spine>
                </package>"#,
        )
        .expect("write");

        zip.start_file("OEBPS/ch1.xhtml", opts).expect("start");
        zip.write_all(b"<html><body><p>Chapter text.</p></body></html>")
            .expect("write");
        zip.start_file("OEBPS/images/first.jpg", opts)
            .expect("start");
        zip.write_all(&[0xFF, 0xD8, 0xFF, 0xE0]).expect("write");
        zip.start_file("OEBPS/images/second.png", opts)
            .expect("start");
        zip.write_all(&[0x89, b'P', b'N', b'G']).expect("write");

        zip.finish().expect("finish");
    }

    let extracted = extract_epub(&cursor.into_inner()).expect("extract");
    let cover = extracted.cover.expect("fallback cover");
    assert_eq!(cover.mime_type, "image/jpeg");
    assert_eq!(cover.bytes, vec![0xFF, 0xD8, 0xFF, 0xE0]);
}

#[test]
fn streams_epub_via_buf_reader_and_skips_non_content_spine_entries() {
    let epub = build_sample_epub();
    let from_slice = extract_epub(&epub).expect("slice");
    let from_reader = extract_epub_from_reader(Cursor::new(&epub)).expect("reader");
    assert_eq!(from_reader.metadata, from_slice.metadata);
    assert_eq!(from_reader.text, from_slice.text);
    assert_eq!(from_reader.chapter_count, from_slice.chapter_count);

    assert!(is_content_media_type("application/xhtml+xml"));
    assert!(is_content_media_type("text/html"));
    assert!(!is_content_media_type("image/svg+xml"));
    assert!(!is_content_media_type("text/css"));
    assert!(!is_content_media_type("audio/mpeg"));
}

#[test]
fn preallocates_opf_manifest_and_spine_with_exact_entry_counts() {
    let opf = r#"<?xml version="1.0"?>
            <opf:package xmlns:opf="http://www.idpf.org/2007/opf" version="3.0">
              <opf:manifest>
                <opf:item id="c1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
                <opf:item id="c2" href="ch2.xhtml" media-type="application/xhtml+xml"/>
                <opf:item id="img" href="cover.png" media-type="image/png" properties="cover-image"/>
              </opf:manifest>
              <opf:spine>
                <opf:itemref idref="c1"/>
                <opf:itemref idref="c2"/>
              </opf:spine>
            </opf:package>"#;
    assert_eq!(count_opf_entries(opf), (3, 2));
    let parsed = parse_opf(opf);
    assert_eq!(parsed.manifest.len(), 3);
    assert_eq!(parsed.spine.len(), 2);
    assert!(parsed.manifest.capacity() >= 3);
    assert!(parsed.spine.capacity() >= 2);
}

#[test]
fn short_circuits_cover_lookup_with_meta_then_property_then_first_image_priority() {
    let opf_meta = r#"<package version="2.0">
            <metadata><meta name="cover" content="explicit-meta"/></metadata>
            <manifest>
                <item id="first-img" href="first.jpg" media-type="image/jpeg"/>
                <item id="prop-cov" href="prop.png" media-type="image/png" properties="cover-image"/>
                <item id="explicit-meta" href="meta.webp" media-type="image/webp"/>
            </manifest>
        </package>"#;
    let parsed_meta = parse_opf(opf_meta);
    assert_eq!(
        parsed_meta.cover_item().map(|item| item.href.as_str()),
        Some("meta.webp")
    );

    let opf_prop = r#"<package version="3.0">
            <manifest>
                <item id="first-img" href="first.jpg" media-type="image/jpeg"/>
                <item id="prop-cov" href="prop.png" media-type="image/png" properties="cover-image"/>
                <item id="later-cov" href="later.png" media-type="image/png" properties="cover-image"/>
            </manifest>
        </package>"#;
    let parsed_prop = parse_opf(opf_prop);
    assert_eq!(
        parsed_prop.cover_item().map(|item| item.href.as_str()),
        Some("prop.png")
    );
}

#[test]
fn streams_xhtml_chapter_stripping_in_single_pass_with_utf8_budget_bound() {
    let mut out = String::with_capacity(64);
    let ch1 = "<html><body><style>.x{}</style><script>bad()</script><h1>Ch 1</h1><p>Hello 🦀 world</p></body></html>";
    let ch2 = "<html><body><p>Second chapter content here</p></body></html>";

    assert!(append_stripped_xml_text(ch1, &mut out, 100));
    assert_eq!(out, "Ch 1 Hello 🦀 world");
    assert!(append_stripped_xml_text(ch2, &mut out, 30));
    assert!(out.len() <= 30);
    assert!(out.starts_with("Ch 1 Hello 🦀 world\n\nSecond"));
    assert!(!out.contains("bad()"));
    assert!(matches!(
        percent_decode("OEBPS/ch1.xhtml"),
        Cow::Borrowed(_)
    ));
}

#[test]
fn rejects_zip_bomb_decompression_ratio_entry_count_and_total_uncompressed_caps() {
    let mut bomb_cursor = Cursor::new(Vec::new());
    {
        let mut zip = zip::ZipWriter::new(&mut bomb_cursor);
        let opts = SimpleFileOptions::default();
        zip.start_file("OEBPS/bomb.xhtml", opts).expect("start");
        // 256 KiB of zeros deflates to a few hundred bytes (> 500:1 ratio).
        zip.write_all(&vec![0u8; 256 * 1024]).expect("write");
        zip.finish().expect("finish");
    }
    let bomb_bytes = bomb_cursor.into_inner();
    assert!(matches!(
        extract_epub(&bomb_bytes),
        Err(EpubError::DecompressionBomb { .. })
    ));

    let sample = build_sample_epub();
    let mut archive = ZipArchive::new(Cursor::new(&sample)).expect("archive");
    assert!(matches!(
        validate_archive_limits(
            &mut archive,
            2,
            MAX_TOTAL_UNCOMPRESSED_BYTES,
            MAX_DECOMPRESSION_RATIO
        ),
        Err(EpubError::TooManyEntries { count: 4, limit: 2 })
    ));
    assert!(matches!(
        validate_archive_limits(&mut archive, MAX_ZIP_ENTRIES, 32, MAX_DECOMPRESSION_RATIO),
        Err(EpubError::TotalUncompressedTooLarge { limit: 32, .. })
    ));
}

#[test]
fn rejects_zip_slip_traversal_and_absolute_paths_inside_epub_archives() {
    for bad in [
        "/etc/passwd",
        r"\Windows\System32\cmd.exe",
        "C:/Users/secret.txt",
        r"C:\Users\secret.txt",
        "OEBPS/../../escape.txt",
    ] {
        assert!(
            matches!(sanitize_archive_path(bad), Err(EpubError::UnsafePath(_))),
            "bad={bad}"
        );
    }
    assert!(matches!(
        resolve_relative(Path::new("OEBPS"), "/etc/passwd"),
        Err(EpubError::UnsafePath(_))
    ));

    for entry_name in ["../escape.txt", "/etc/passwd"] {
        let mut cursor = Cursor::new(Vec::new());
        {
            let mut zip = zip::ZipWriter::new(&mut cursor);
            let opts = SimpleFileOptions::default();
            zip.start_file(entry_name, opts).expect("start");
            zip.write_all(b"evil").expect("write");
            zip.finish().expect("finish");
        }
        assert!(
            matches!(
                extract_epub(&cursor.into_inner()),
                Err(EpubError::UnsafePath(_))
            ),
            "entry={entry_name}"
        );
    }
}
