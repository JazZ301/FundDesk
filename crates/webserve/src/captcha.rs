use rand::Rng;

const WIDTH: u32 = 130;
const HEIGHT: u32 = 44;

const DIGITS: [[u8; 7]; 10] = [
    [
        0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110,
    ],
    [
        0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111,
    ],
    [
        0b11111, 0b00010, 0b00100, 0b00010, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010,
    ],
    [
        0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110,
    ],
    [
        0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110,
    ],
    [
        0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100,
    ],
];

pub fn random_code() -> String {
    let mut rng = rand::thread_rng();
    (0..5)
        .map(|_| char::from(b'0' + rng.gen_range(0..10)))
        .collect()
}

pub fn render_png(code: &str) -> Result<Vec<u8>, String> {
    let mut pixels = vec![0u8; (WIDTH * HEIGHT * 4) as usize];
    let mut rng = rand::thread_rng();
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let shade = 244u8.saturating_sub((x * 3 / WIDTH) as u8);
            set_pixel(&mut pixels, x, y, shade, shade.saturating_add(2), 252);
        }
    }

    for _ in 0..7 {
        let x0 = rng.gen_range(0..WIDTH as i32);
        let y0 = rng.gen_range(0..HEIGHT as i32);
        let x1 = rng.gen_range(0..WIDTH as i32);
        let y1 = rng.gen_range(0..HEIGHT as i32);
        draw_line(
            &mut pixels,
            x0,
            y0,
            x1,
            y1,
            rng.gen_range(155..220) as u8,
            rng.gen_range(170..230) as u8,
            rng.gen_range(190..245) as u8,
        );
    }
    for _ in 0..90 {
        let x = rng.gen_range(0..WIDTH);
        let y = rng.gen_range(0..HEIGHT);
        set_pixel(
            &mut pixels,
            x,
            y,
            rng.gen_range(120..210) as u8,
            rng.gen_range(130..215) as u8,
            rng.gen_range(150..235) as u8,
        );
    }

    let scale = 4i32;
    for (index, ch) in code.chars().take(5).enumerate() {
        let Some(digit) = ch.to_digit(10).map(|value| value as usize) else {
            continue;
        };
        let base_x = 10 + index as i32 * 24;
        let base_y = 8 + rng.gen_range(-2..3) as i32;
        let red = rng.gen_range(28..95) as u8;
        let green = rng.gen_range(55..120) as u8;
        let blue = rng.gen_range(110..190) as u8;
        for (row, bits) in DIGITS[digit].iter().enumerate() {
            for col in 0..5 {
                if bits & (1 << (4 - col)) == 0 {
                    continue;
                }
                for dy in 0..scale {
                    for dx in 0..scale {
                        let x = base_x + col as i32 * scale + dx;
                        let y = base_y + row as i32 * scale + dy;
                        if x >= 0 && y >= 0 && x < WIDTH as i32 && y < HEIGHT as i32 {
                            set_pixel(&mut pixels, x as u32, y as u32, red, green, blue);
                        }
                    }
                }
            }
        }
    }

    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, WIDTH, HEIGHT);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder
            .write_header()
            .map_err(|error| format!("验证码编码失败：{error}"))?;
        writer
            .write_image_data(&pixels)
            .map_err(|error| format!("验证码写入失败：{error}"))?;
    }
    Ok(out)
}

fn set_pixel(pixels: &mut [u8], x: u32, y: u32, red: u8, green: u8, blue: u8) {
    if x >= WIDTH || y >= HEIGHT {
        return;
    }
    let index = ((y * WIDTH + x) * 4) as usize;
    pixels[index] = red;
    pixels[index + 1] = green;
    pixels[index + 2] = blue;
    pixels[index + 3] = 255;
}

fn draw_line(
    pixels: &mut [u8],
    mut x0: i32,
    mut y0: i32,
    x1: i32,
    y1: i32,
    red: u8,
    green: u8,
    blue: u8,
) {
    let dx = (x1 - x0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let dy = -(y1 - y0).abs();
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut error = dx + dy;
    loop {
        if x0 >= 0 && y0 >= 0 && x0 < WIDTH as i32 && y0 < HEIGHT as i32 {
            set_pixel(pixels, x0 as u32, y0 as u32, red, green, blue);
        }
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * error;
        if e2 >= dy {
            error += dy;
            x0 += sx;
        }
        if e2 <= dx {
            error += dx;
            y0 += sy;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_five_digits() {
        let code = random_code();
        assert_eq!(code.len(), 5);
        assert!(code.chars().all(|ch| ch.is_ascii_digit()));
    }

    #[test]
    fn renders_png_signature() {
        let png = render_png("1234").expect("render captcha");
        assert_eq!(&png[..8], b"\x89PNG\r\n\x1a\n");
    }
}
