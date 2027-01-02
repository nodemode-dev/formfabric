//! What a sample is cut to: the body's own measurements, or a letter size worn by that body. The girths are the
//! middle of the band of the size chart in `python/formfabric/assist/sizes.py`; the rest is graded from the
//! body's own shoulder by how far the size's chest is from the body's.

use super::info::Info;

pub const LETTERS: [&str; 10] = ["XXS", "XS", "S", "M", "L", "XL", "XXL", "3XL", "4XL", "5XL"];
const WOMEN_BUST: [f64; 11] = [76.0, 80.0, 84.0, 88.0, 94.0, 100.0, 106.0, 112.0, 118.0, 124.0, 130.0];
const WOMEN_HIP: [f64; 11] = [84.0, 88.0, 92.0, 96.0, 102.0, 108.0, 114.0, 120.0, 126.0, 132.0, 138.0];
const MEN_CHEST: [f64; 11] = [78.0, 82.0, 88.0, 94.0, 100.0, 106.0, 112.0, 118.0, 124.0, 130.0, 136.0];
const MEN_HIP: [f64; 11] = [80.0, 84.0, 90.0, 96.0, 102.0, 108.0, 114.0, 120.0, 126.0, 132.0, 138.0];
const STEP_MM: f64 = 60.0;

/// Millimetres added for one size step, 60 mm of chest.
const NECK: f64 = 2.5;
const SHOULDER: f64 = 6.0;
const DEPTH: f64 = 7.0;
const LENGTH: f64 = 14.0;
const SLEEVE: f64 = 6.0;
const UPPER_ARM: f64 = 18.0;

/// Chest and hip girth in mm that a letter size stands for, the middle of its band in the chart.
pub fn girths(size: &str, men: bool) -> Option<[f64; 2]> {
    let i = LETTERS.iter().position(|l| *l == size)?;
    let (upper, lower) = if men { (MEN_CHEST, MEN_HIP) } else { (WOMEN_BUST, WOMEN_HIP) };
    Some([upper, lower].map(|band| (band[i] + band[i + 1]) * 5.0))
}

#[derive(Clone)]
pub struct Cut {
    pub size: Option<&'static str>,
    pub chart: Option<&'static str>,
    pub bust: f64,
    pub hip: f64,
    steps: f64,
}

impl Cut {
    pub fn body(info: &Info) -> Cut {
        Cut { size: None, chart: None, bust: info.measure("bust").max(600.0), hip: info.measure("hip").max(700.0), steps: 0.0 }
    }

    pub fn letter(info: &Info, size: &str, men: bool) -> Option<Cut> {
        let i = LETTERS.iter().position(|l| *l == size)?;
        let [bust, hip] = girths(size, men)?;
        Some(Cut { size: Some(LETTERS[i]), chart: Some(if men { "men" } else { "women" }), bust, hip, steps: (bust - info.measure("bust").max(600.0)) / STEP_MM })
    }

    pub fn neck(&self) -> f64 {
        NECK * self.steps
    }

    pub fn shoulder(&self) -> f64 {
        SHOULDER * self.steps
    }

    pub fn depth(&self) -> f64 {
        DEPTH * self.steps
    }

    pub fn length(&self) -> f64 {
        LENGTH * self.steps
    }

    pub fn sleeve(&self) -> f64 {
        SLEEVE * self.steps
    }

    pub fn upper_arm(&self) -> f64 {
        UPPER_ARM * self.steps
    }
}
