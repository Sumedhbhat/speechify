pub type Area = [f64; 4];

pub const SLACK: f64 = 4.0;

pub fn over(areas: &[Area], pointer: (f64, f64), origin: (f64, f64), scale: f64) -> bool {
    let x = (pointer.0 - origin.0) / scale;
    let y = (pointer.1 - origin.1) / scale;
    areas.iter().any(|&[left, top, width, height]| {
        width > 0.0
            && height > 0.0
            && x >= left - SLACK
            && x <= left + width + SLACK
            && y >= top - SLACK
            && y <= top + height + SLACK
    })
}
