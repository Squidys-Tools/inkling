use super::*;

fn reference_rasterize(
    blobs: &[GooBlob],
    width: usize,
    height: usize,
    threshold: f32,
    tint_rgb: [u8; 3],
) -> Vec<u8> {
    let mut out = vec![0_u8; width * height * 4];
    #[allow(clippy::cast_precision_loss)]
    let inv_w = 1.0 / (width as f32);
    #[allow(clippy::cast_precision_loss)]
    let inv_h = 1.0 / (height as f32);
    let edge0 = threshold - 0.12;
    let edge1 = threshold + 0.12;
    for y in 0..height {
        #[allow(clippy::cast_precision_loss)]
        let py = (y as f32 + 0.5) * inv_h;
        for x in 0..width {
            #[allow(clippy::cast_precision_loss)]
            let px = (x as f32 + 0.5) * inv_w;
            let field = sample_goo_field(blobs, px, py);
            let t = ((field - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
            let alpha_f = t * t * (3.0 - 2.0 * t);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let alpha = (alpha_f * 255.0).round().clamp(0.0, 255.0) as u8;
            let idx = (y * width + x) * 4;
            out[idx] = tint_rgb[0];
            out[idx + 1] = tint_rgb[1];
            out[idx + 2] = tint_rgb[2];
            out[idx + 3] = alpha;
        }
    }
    out
}

#[test]
fn goo_connector_solver_matches_midpoint_field_without_sqrt() {
    let blobs = [
        GooBlob {
            x: 0.2,
            y: 0.5,
            radius: 0.2,
        },
        GooBlob {
            x: 0.45,
            y: 0.5,
            radius: 0.2,
        },
        GooBlob {
            x: 0.9,
            y: 0.9,
            radius: 0.1,
        },
        GooBlob {
            x: f32::NAN,
            y: 0.5,
            radius: 0.2,
        },
    ];

    let threshold = 2.0_f32;
    assert!(blobs_connect(blobs[0], blobs[1], threshold));
    assert!(!blobs_connect(blobs[0], blobs[2], threshold));
    assert!(!blobs_connect(blobs[0], blobs[3], threshold));

    let mut connectors = Vec::with_capacity(8);
    let initial_ptr = connectors.as_ptr();
    solve_goo_connectors(&blobs, threshold, &mut connectors);
    assert_eq!(connectors.len(), 1);
    assert_eq!(connectors[0].a, 0);
    assert_eq!(connectors[0].b, 1);
    assert!((connectors[0].mid_x - 0.325).abs() < 1e-6);
    assert!((connectors[0].mid_y - 0.5).abs() < 1e-6);
    let expected_strength = sample_goo_field(&[blobs[0], blobs[1]], 0.325, 0.5);
    assert!((connectors[0].strength - expected_strength).abs() < 1e-4);

    // Re-running reuses capacity without reallocating.
    solve_goo_connectors(&blobs, threshold, &mut connectors);
    assert_eq!(connectors.as_ptr(), initial_ptr);
    assert_eq!(connectors.len(), 1);
}

#[test]
fn evaluate_into_and_rasterizer_reuse_buffers_with_exact_parity() {
    let blobs: Vec<GooBlob> = (0_u16..24)
        .map(|i| GooBlob {
            x: f32::from((i * 17) % 100) / 100.0,
            y: f32::from((i * 23) % 100) / 100.0,
            radius: 0.07,
        })
        .collect();

    let mut short_field = vec![0.0_f32; 15];
    assert_eq!(evaluate_into(&blobs, 4, 4, &mut short_field), 0);

    let mut field = vec![0.0_f32; 12 * 10];
    let written = evaluate_into(&blobs, 12, 10, &mut field);
    assert_eq!(written, 120);
    for y in 0..10 {
        for x in 0..12 {
            #[allow(clippy::cast_precision_loss)]
            let expected =
                sample_goo_field(&blobs, (x as f32 + 0.5) / 12.0, (y as f32 + 0.5) / 10.0);
            assert!((field[y * 12 + x] - expected).abs() <= 1e-4 * expected.max(1.0));
        }
    }

    let mut rasterizer = GooRasterizer::with_blob_capacity(24);
    let prep_ptr = rasterizer.prepared.as_ptr();
    let dy_ptr = rasterizer.row_dy_sq.as_ptr();

    let mut field_reuse = vec![0.0_f32; 12 * 10];
    let mut rgba_reuse = vec![0_u8; 16 * 16 * 4];
    let mut rgba_direct = vec![0_u8; 16 * 16 * 4];
    rasterize_goo_mask(&blobs, 16, 16, 1.1, [180, 90, 50], &mut rgba_direct);

    for _ in 0..5 {
        assert_eq!(
            rasterizer.evaluate_into(&blobs, 12, 10, &mut field_reuse),
            120
        );
        assert_eq!(field_reuse, field);
        rasterizer.rasterize_into(&blobs, 16, 16, 1.1, [180, 90, 50], &mut rgba_reuse);
        assert_eq!(rgba_reuse, rgba_direct);
        assert_eq!(rasterizer.prepared.as_ptr(), prep_ptr);
        assert_eq!(rasterizer.row_dy_sq.as_ptr(), dy_ptr);
    }
}

#[test]
fn bounding_box_culling_is_bit_exact_for_sparse_edge_and_negative_thresholds() {
    let cases: &[(&[GooBlob], f32)] = &[
        (
            &[GooBlob {
                x: 0.15,
                y: 0.2,
                radius: 0.08,
            }],
            1.0,
        ),
        (
            &[
                GooBlob {
                    x: 0.05,
                    y: 0.05,
                    radius: 0.1,
                },
                GooBlob {
                    x: 0.95,
                    y: 0.92,
                    radius: 0.09,
                },
            ],
            1.4,
        ),
        (
            &[GooBlob {
                x: 0.5,
                y: 0.5,
                radius: 0.001,
            }],
            50.0,
        ),
        (
            &[GooBlob {
                x: 0.5,
                y: 0.5,
                radius: 0.15,
            }],
            0.05,
        ),
    ];

    for &(blobs, threshold) in cases {
        let mut actual = vec![0_u8; 32 * 24 * 4];
        rasterize_goo_mask(blobs, 32, 24, threshold, [200, 120, 80], &mut actual);
        let expected = reference_rasterize(blobs, 32, 24, threshold, [200, 120, 80]);
        assert_eq!(actual, expected);
    }
}

#[test]
fn row_precomputed_dy_sq_matches_reference_on_nonsquare_and_many_blobs() {
    let many_blobs: Vec<GooBlob> = (0_u16..20)
        .map(|i| GooBlob {
            x: f32::from((i * 19) % 100) / 100.0,
            y: f32::from((i * 31) % 100) / 100.0,
            radius: 0.06 + f32::from(i % 4) * 0.015,
        })
        .collect();
    let mut actual = vec![0_u8; 29 * 17 * 4];
    rasterize_goo_mask(&many_blobs, 29, 17, 1.2, [90, 140, 200], &mut actual);
    let expected = reference_rasterize(&many_blobs, 29, 17, 1.2, [90, 140, 200]);
    assert_eq!(actual, expected);
}

#[test]
fn hoisted_rasterize_matches_reference_pixel_for_pixel() {
    let blobs = [
        GooBlob {
            x: 0.3,
            y: 0.4,
            radius: 0.2,
        },
        GooBlob {
            x: 0.7,
            y: 0.65,
            radius: 0.18,
        },
        GooBlob {
            x: f32::NAN,
            y: 0.5,
            radius: 0.2,
        },
        GooBlob {
            x: 0.2,
            y: 0.2,
            radius: -0.1,
        },
    ];
    let mut actual = vec![0_u8; 24 * 24 * 4];
    rasterize_goo_mask(&blobs, 24, 24, 1.0, [210, 110, 60], &mut actual);
    let expected = reference_rasterize(&blobs, 24, 24, 1.0, [210, 110, 60]);
    assert_eq!(actual, expected);
}

#[test]
fn metaball_field_peaks_at_blob_center_and_rasterizes_cleanly() {
    let blobs = [GooBlob {
        x: 0.5,
        y: 0.5,
        radius: 0.25,
    }];
    let center = sample_goo_field(&blobs, 0.5, 0.5);
    let corner = sample_goo_field(&blobs, 0.0, 0.0);
    assert!(center > corner * 10.0);

    let mut rgba = vec![0_u8; 16 * 16 * 4];
    rasterize_goo_mask(&blobs, 16, 16, 1.0, [210, 110, 60], &mut rgba);
    // Center pixel (8, 8) must be opaque; corner pixel (0, 0) must be transparent.
    assert_eq!(rgba[(8 * 16 + 8) * 4 + 3], 255);
    assert_eq!(rgba[3], 0);
}

#[test]
fn converts_hex_swatches_to_gpu_uniforms() {
    let rgb = hex_to_uniform_rgb("#ff8000");
    assert!((rgb[0] - 1.0).abs() < 1e-4);
    assert!((rgb[1] - (128.0 / 255.0)).abs() < 1e-4);
    assert!(rgb[2].abs() < 1e-4);
}

#[test]
fn handles_invalid_hex_strings_and_zero_radius_metaballs_without_nan() {
    for bad in ["", "#fff", "#zzzzzz", "#ffZZZZ", "a😀b", "ééé"] {
        assert_eq!(hex_to_uniform_rgb(bad), NEUTRAL_FALLBACK_RGB);
    }

    let degenerate = [
        GooBlob {
            x: 0.5,
            y: 0.5,
            radius: 0.0,
        },
        GooBlob {
            x: 0.5,
            y: 0.5,
            radius: -0.2,
        },
        GooBlob {
            x: f32::NAN,
            y: 0.5,
            radius: 0.3,
        },
    ];
    let val = sample_goo_field(&degenerate, 0.5, 0.5);
    assert!(val.is_finite());
    assert!((val - 0.0).abs() < f32::EPSILON);

    let mut rgba = vec![0_u8; 8 * 8 * 4];
    rasterize_goo_mask(&degenerate, 8, 8, 1.0, [100, 120, 140], &mut rgba);
    assert!(rgba.as_chunks::<4>().0.iter().all(|px| px[3] == 0));
}
