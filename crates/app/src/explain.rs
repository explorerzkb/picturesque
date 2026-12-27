//! Why a photo scored as it did, in words (`docs/features/ai.rst`).
//!
//! Turns a photo's analysis into a short list of reasons, good and bad,
//! for the loupe: only notable values are mentioned, so an unremarkable
//! photo gets few reasons.

use serde::Serialize;
use ts_rs::TS;

use crate::analysis::clip::AestheticView;
use crate::analysis::faces::{FaceView, signal};
use crate::analysis::technical::QualityView;

/// Whether a reason raises or lowers the score.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum Tone {
    Good,
    Bad,
    Info,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ReasonView {
    pub tone: Tone,
    pub text: String,
}

/// What is known about one photo.
#[derive(Debug, Clone, Copy, Default)]
pub struct Signals<'a> {
    pub quality: Option<&'a QualityView>,
    pub aesthetic: Option<&'a AestheticView>,
    /// The personal taste score, 0–1.
    pub taste: Option<f32>,
    /// The critique's percentile among the library's critiques, 0–1.
    pub critique: Option<f32>,
    /// A RAW photo's critique rating and the potential rating it was raised
    /// toward, when the potential raised it.
    pub raw_potential: Option<(f32, f32)>,
    pub faces: Option<&'a [FaceView]>,
}

/// The photo's place in its series.
#[derive(Debug, Clone, Copy)]
pub struct SeriesPlace<'a> {
    /// 1 for the best-ranked photo.
    pub rank: usize,
    pub size: usize,
    pub is_best: bool,
    pub best_chosen: bool,
    /// The best photo's signals (when this photo is not the best).
    pub best: Signals<'a>,
}

/// A rating without a trailing `.0`.
fn rating(v: f32) -> String {
    if (v - v.round()).abs() < 0.05 {
        format!("{:.0}", v.round())
    } else {
        format!("{v:.1}")
    }
}

fn percent(v: f32) -> String {
    format!("{}%", (v * 100.0).round())
}

fn reason(tone: Tone, text: impl Into<String>) -> ReasonView {
    ReasonView {
        tone,
        text: text.into(),
    }
}

fn eyes_closed(s: &Signals<'_>) -> Option<bool> {
    s.faces.and_then(signal).and_then(|f| f.eyes_closed())
}

/// The reasons for a photo's score, most important first.
pub fn reasons(photo: Signals<'_>, series: Option<SeriesPlace<'_>>) -> Vec<ReasonView> {
    let mut out = Vec::new();
    if let Some(place) = series {
        if place.is_best {
            out.push(reason(
                Tone::Good,
                if place.best_chosen {
                    format!("你选的本组最佳（共 {} 张）", place.size)
                } else {
                    format!("本组最佳（共 {} 张）", place.size)
                },
            ));
        } else {
            out.push(reason(
                Tone::Info,
                format!("本组第 {} 名（共 {} 张）", place.rank, place.size),
            ));
            let best = place.best;
            if eyes_closed(&photo) == Some(true) && eyes_closed(&best) == Some(false) {
                out.push(reason(Tone::Bad, "本组最佳照片中，人物睁着眼"));
            }
            if let (Some(q), Some(b)) = (photo.quality, best.quality)
                && b.sharpness > q.sharpness + 0.1
            {
                out.push(reason(Tone::Bad, "本组最佳更清晰"));
            }
            if let (Some(a), Some(b)) = (photo.aesthetic, best.aesthetic)
                && b.score > a.score + 0.1
            {
                out.push(reason(Tone::Bad, "本组最佳的美感评分更高"));
            }
        }
    }
    if let Some(face) = photo.faces.and_then(signal) {
        match face.eyes_closed() {
            Some(true) if face.blinking > 1 => out.push(reason(
                Tone::Bad,
                format!(
                    "{1} 人中有 {0} 人闭眼，得分降至原来的 {2}",
                    face.blinking,
                    face.judged,
                    percent(face.eyes_factor())
                ),
            )),
            Some(true) => out.push(reason(Tone::Bad, "有人闭眼，得分减半")),
            Some(false) => out.push(reason(Tone::Good, "未检测到闭眼")),
            None => {}
        }
        if face.sharpness >= 0.7 {
            out.push(reason(Tone::Good, "人脸对焦准确"));
        } else if face.sharpness <= 0.35 {
            out.push(reason(
                Tone::Bad,
                format!("人脸不够清晰（清晰度 {}）", percent(face.sharpness)),
            ));
        }
    }
    if let Some(q) = photo.quality {
        if q.sharpness >= 0.7 {
            out.push(reason(
                Tone::Good,
                format!("画面清晰（清晰度 {}）", percent(q.sharpness)),
            ));
        } else if q.sharpness <= 0.35 {
            out.push(reason(
                Tone::Bad,
                format!("画面模糊或失焦（清晰度 {}）", percent(q.sharpness)),
            ));
        }
        if q.exposure >= 0.85 {
            out.push(reason(Tone::Good, "曝光合适"));
        } else if q.exposure < 0.6 {
            out.push(reason(
                Tone::Bad,
                if q.highlights_clipped > q.shadows_clipped {
                    "曝光过度，高光细节丢失"
                } else {
                    "曝光不足，暗部细节丢失"
                },
            ));
        }
        if q.noise < 0.4 {
            out.push(reason(
                Tone::Bad,
                format!("噪点较多（纯净度 {}）", percent(q.noise)),
            ));
        }
    }
    if let Some(a) = photo.aesthetic {
        if a.score >= 0.6 {
            out.push(reason(
                Tone::Good,
                format!("美感评分较高（{}）", percent(a.score)),
            ));
        } else if a.score <= 0.25 {
            out.push(reason(
                Tone::Bad,
                format!("美感评分较低（{}）", percent(a.score)),
            ));
        }
    }
    if let Some(t) = photo.taste {
        if t >= 0.7 {
            out.push(reason(
                Tone::Good,
                format!("与常留下的照片相似（偏好评分 {}）", percent(t)),
            ));
        } else if t <= 0.3 {
            out.push(reason(
                Tone::Bad,
                format!("与常排除的照片相似（偏好评分 {}）", percent(t)),
            ));
        }
    }
    if let Some(c) = photo.critique {
        if c >= 0.8 {
            out.push(reason(
                Tone::Good,
                format!(
                    "评片得分排在图库前 {}%",
                    (((1.0 - c) * 100.0).round() as i32).max(1)
                ),
            ));
        } else if c <= 0.2 {
            out.push(reason(
                Tone::Bad,
                format!(
                    "评片得分排在图库后 {}%",
                    ((c * 100.0).round() as i32).max(1)
                ),
            ));
        }
    }
    if let Some((rated, potential)) = photo.raw_potential {
        out.push(reason(
            Tone::Info,
            format!(
                "RAW 原片得分 {}，后期处理后预计可达 {} 分。已按后期潜力加分。",
                rating(rated),
                rating(potential)
            ),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quality(sharpness: f32, exposure: f32, noise: f32) -> QualityView {
        QualityView {
            sharpness,
            exposure,
            noise,
            overall: 0.5,
            highlights_clipped: 0.2,
            shadows_clipped: 0.0,
        }
    }

    fn face(eyes_closed: Option<bool>, sharpness: f32) -> FaceView {
        FaceView {
            x: 0.3,
            y: 0.2,
            width: 0.3,
            height: 0.4,
            score: 0.9,
            eyes_closed,
            eye_openness: None,
            yaw: None,
            sharpness,
        }
    }

    fn texts(r: &[ReasonView]) -> Vec<(Tone, &str)> {
        r.iter().map(|r| (r.tone, r.text.as_str())).collect()
    }

    #[test]
    fn a_raw_photo_lifted_by_its_potential_says_so() {
        // (lift, expected reason)
        let cases = [
            (None, None),
            (
                Some((6.0, 8.0)),
                Some("RAW 原片得分 6，后期处理后预计可达 8 分。已按后期潜力加分。"),
            ),
            (
                Some((6.5, 8.0)),
                Some("RAW 原片得分 6.5，后期处理后预计可达 8 分。已按后期潜力加分。"),
            ),
        ];
        for (lift, expected) in cases {
            let r = reasons(
                Signals {
                    raw_potential: lift,
                    ..Default::default()
                },
                None,
            );
            let got: Vec<_> = texts(&r);
            match expected {
                Some(text) => assert_eq!(got, [(Tone::Info, text)]),
                None => assert!(got.is_empty()),
            }
        }
    }

    #[test]
    fn a_good_photo_lists_its_strengths() {
        let q = quality(0.9, 0.95, 0.9);
        let a = AestheticView {
            score: 0.72,
            rating: 5.9,
        };
        let faces = [face(Some(false), 0.8)];
        let r = reasons(
            Signals {
                quality: Some(&q),
                aesthetic: Some(&a),
                taste: Some(0.81),
                critique: Some(0.93),
                faces: Some(&faces),
                ..Default::default()
            },
            Some(SeriesPlace {
                rank: 1,
                size: 4,
                is_best: true,
                best_chosen: false,
                best: Signals::default(),
            }),
        );
        assert_eq!(
            texts(&r),
            [
                (Tone::Good, "本组最佳（共 4 张）"),
                (Tone::Good, "未检测到闭眼"),
                (Tone::Good, "人脸对焦准确"),
                (Tone::Good, "画面清晰（清晰度 90%）"),
                (Tone::Good, "曝光合适"),
                (Tone::Good, "美感评分较高（72%）"),
                (Tone::Good, "与常留下的照片相似（偏好评分 81%）"),
                (Tone::Good, "评片得分排在图库前 7%"),
            ]
        );
    }

    #[test]
    fn a_weak_photo_says_what_is_wrong_and_why_another_won() {
        let q = quality(0.2, 0.4, 0.3);
        let a = AestheticView {
            score: 0.2,
            rating: 4.9,
        };
        let faces = [face(Some(true), 0.3)];
        let best_q = quality(0.8, 0.9, 0.9);
        let best_a = AestheticView {
            score: 0.6,
            rating: 5.7,
        };
        let best_faces = [face(Some(false), 0.8)];
        let r = reasons(
            Signals {
                quality: Some(&q),
                aesthetic: Some(&a),
                taste: Some(0.12),
                critique: Some(0.04),
                faces: Some(&faces),
                ..Default::default()
            },
            Some(SeriesPlace {
                rank: 3,
                size: 5,
                is_best: false,
                best_chosen: false,
                best: Signals {
                    quality: Some(&best_q),
                    aesthetic: Some(&best_a),
                    taste: None,
                    critique: None,
                    faces: Some(&best_faces),
                    ..Default::default()
                },
            }),
        );
        assert_eq!(
            texts(&r),
            [
                (Tone::Info, "本组第 3 名（共 5 张）"),
                (Tone::Bad, "本组最佳照片中，人物睁着眼"),
                (Tone::Bad, "本组最佳更清晰"),
                (Tone::Bad, "本组最佳的美感评分更高"),
                (Tone::Bad, "有人闭眼，得分减半"),
                (Tone::Bad, "人脸不够清晰（清晰度 30%）"),
                (Tone::Bad, "画面模糊或失焦（清晰度 20%）"),
                (Tone::Bad, "曝光过度，高光细节丢失"),
                (Tone::Bad, "噪点较多（纯净度 30%）"),
                (Tone::Bad, "美感评分较低（20%）"),
                (Tone::Bad, "与常排除的照片相似（偏好评分 12%）"),
                (Tone::Bad, "评片得分排在图库后 4%",),
            ]
        );
    }

    #[test]
    fn unremarkable_or_unanalyzed_photos_get_few_reasons() {
        let q = quality(0.5, 0.7, 0.6);
        assert!(
            reasons(
                Signals {
                    quality: Some(&q),
                    ..Default::default()
                },
                None
            )
            .is_empty()
        );
        assert!(reasons(Signals::default(), None).is_empty());
        let chosen = reasons(
            Signals::default(),
            Some(SeriesPlace {
                rank: 2,
                size: 3,
                is_best: true,
                best_chosen: true,
                best: Signals::default(),
            }),
        );
        assert_eq!(texts(&chosen), [(Tone::Good, "你选的本组最佳（共 3 张）")]);
    }

    #[test]
    fn a_group_with_several_blinks_says_how_many() {
        // Similar-sized faces: three judged, two blinking, one undecided.
        let faces = [
            face(Some(true), 0.8),
            face(Some(true), 0.8),
            face(Some(false), 0.8),
            face(None, 0.8),
        ];
        let r = reasons(
            Signals {
                faces: Some(&faces),
                ..Default::default()
            },
            None,
        );
        assert_eq!(
            texts(&r),
            [
                (Tone::Bad, "3 人中有 2 人闭眼，得分降至原来的 42%"),
                (Tone::Good, "人脸对焦准确"),
            ]
        );
    }
}
