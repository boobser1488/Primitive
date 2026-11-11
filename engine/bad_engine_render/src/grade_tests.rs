use super::*;

/// A stand-in shader carrying the block, in the shape a game's shaders
/// carry it: CRLF line endings, as a checkout on Windows has them, and
/// other constants around it that are not the grade's.
fn shader(lift: &str, saturation: &str) -> String {
    format!(
        "const NOT_THE_GRADE: f32 = 9.0;\r\n{GRADE_FROM}\r\n\
         const GRADE_LUMA: vec3<f32> = vec3<f32>(0.2126, 0.7152, 0.0722);\r\n\
         const GRADE_SATURATION: f32 = {saturation};\r\n\
         const GRADE_FOLIAGE_SATURATION: f32 = 0.5;\r\n\
         const GRADE_OLIVE: f32 = 0.25;\r\n\
         const GRADE_CURVE: f32 = 4.0;\r\n\
         const GRADE_GAIN: f32 = 0.95;\r\n\
         const GRADE_LIFT: vec3<f32> = {lift};\r\n\
         const GRADE_WARM: vec3<f32> = vec3<f32>(0.03, 0.01, -0.02);\r\n\
         fn grade(c: vec3<f32>) -> vec3<f32> {{ return c; }}\r\n\
         {GRADE_TO}\r\nconst GRADE_SATURATION_ELSEWHERE: f32 = 7.0;\r\n"
    )
}

#[test]
fn the_grade_is_read_off_the_block_and_nothing_outside_it() {
    let grade = Grade::read("stand-in", &shader("vec3<f32>(0.01, 0.02, 0.03)", "0.8"));
    assert_eq!(grade.luma, Vec3::new(0.2126, 0.7152, 0.0722));
    assert_eq!(grade.saturation, 0.8);
    assert_eq!(grade.foliage_saturation, 0.5);
    assert_eq!(grade.olive, 0.25);
    assert_eq!(grade.curve, 4.0);
    assert_eq!(grade.gain, 0.95);
    assert_eq!(grade.lift, Vec3::new(0.01, 0.02, 0.03));
    assert_eq!(grade.warm, Vec3::new(0.03, 0.01, -0.02));
    assert!(!shared_block("stand-in", &shader("vec3<f32>(0.0, 0.0, 0.0)", "1.0")).contains('\r'));
}

/// **Black comes out as the lift, and the lift alone**: whatever the
/// curve and the warmth, a colour of nothing has nothing for them to work
/// on. What a cave's darkest pixel is rests on this.
#[test]
fn black_grades_to_exactly_the_lift() {
    let grade = Grade::read("stand-in", &shader("vec3<f32>(0.01, 0.02, 0.03)", "0.8"));
    assert_eq!(grade.apply(Vec3::ZERO), grade.lift);
    // A negative colour (an overshoot out of a blend) is black, not less.
    assert_eq!(grade.apply(Vec3::splat(-0.5)), grade.lift);
}

/// A grey has no green leading it: neither the foliage's saturation nor
/// the turn to olive may touch it, so it comes out grey bar the warmth.
#[test]
fn a_grey_is_never_taken_for_foliage() {
    let mut grade = Grade::read("stand-in", &shader("vec3<f32>(0.0, 0.0, 0.0)", "0.8"));
    grade.warm = Vec3::ZERO;
    for v in [0.1f32, 0.4, 0.9] {
        let out = grade.apply(Vec3::splat(v));
        assert!((out.x - out.y).abs() < 1e-6 && (out.y - out.z).abs() < 1e-6, "grey {v} graded to {out:?}");
    }
}

#[test]
#[should_panic(expected = "stand-in has no shared grade")]
fn a_shader_without_the_block_is_refused_by_name() {
    Grade::read("stand-in", "const GRADE_SATURATION: f32 = 1.0;");
}
