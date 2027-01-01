//! Meta Quest (Touch) prompts in place of the title's Xbox button pictures,
//! for the VR controllers as `vr_controller_pad` maps them to the pad: grips
//! as the shoulders, triggers as the triggers, A, B, X and Y as themselves,
//! the left menu button as Menu, and, as Touch controllers have no
//! direction pad, the right thumbrest touched, the right stick held in, or
//! the left grip closed, with the left stick as the direction pad.
//!
//! The shoulders become tags reading LG and RG (grip), drawn as the
//! PlayStation style draws its L1 and R1, and the direction pad four arrows
//! round a T (thumbrest) or R (right stick), the pressed ones bright and the others dim. With the
//! left grip it is what the hand does: that grip's tag, and under it the left stick with the arrows
//! round it. A, B,
//! X and Y, the triggers, the sticks, their clicks, Menu and View keep the
//! title's own pictures: they are the same controls on Touch (View has no
//! Touch button), and the title's letters are already a plain black on a
//! white disc (Series 1.0.2.1).

use std::collections::HashMap;

use larp_core::pad::PadControl;
use larp_formats::gfx::{self, Contour, Movie, ShapeBody};

use super::playstation::{
    self, CELL_MIDDLE, Redraw as PsRedraw, Twips, circle, lettering, look, polygon, rounded,
    rounded_box,
};
use super::{BLACK, CELL_TWIPS, DpadWith, Glyph, Icons, Refusal, WHITE, controls, dpad, read_icons};

/// The direction pad's arrows round the T, as shares of the icon's cell:
/// how far each reaches from the middle, its width, and the gap from the
/// middle to its point; and the T's height.
const DPAD_REACH: f64 = 0.47;
const DPAD_WIDTH: f64 = 0.24;
const DPAD_GAP: f64 = 0.19;
const DPAD_LETTER: f64 = 0.24;
const DPAD_PRESSED: [u8; 4] = [0xFF; 4];
const DPAD_IDLE: [u8; 4] = [0x8A, 0x8A, 0x8A, 0xFF];
/// The left grip's tag at the top and the left stick under it, as shares of the cell: the tag's
/// size and corner, the stick's middle from the top and its radius, how tall the letters are on
/// either, and an arrow's width and its two distances from the stick's middle.
const GRIP_TAG: [f64; 2] = [0.68, 0.335];
const GRIP_CORNER: f64 = 0.09;
const GRIP_STICK: [f64; 2] = [0.675, 0.20];
const GRIP_LETTERS: [f64; 2] = [0.225, 0.235];
const GRIP_ARROW: [f64; 3] = [0.30, 0.215, 0.325];

/// What an icon becomes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Redraw {
    /// A grip: as the PlayStation style's shoulder tags.
    Grip(&'static str),
    /// The back shape becomes the arrows not pressed, dim, and the front
    /// shape the pressed ones and the T, bright; the others go.
    Dpad(&'static [PadControl]),
}

fn redraw(controls: &'static [PadControl]) -> Option<Redraw> {
    use PadControl as C;
    let pad = |control: &PadControl| matches!(control, C::Up | C::Down | C::Left | C::Right);
    Some(match controls {
        [C::LeftShoulder] => Redraw::Grip("LG"),
        [C::RightShoulder] => Redraw::Grip("RG"),
        _ if !controls.is_empty() && controls.iter().all(pad) => Redraw::Dpad(controls),
        _ => return None,
    })
}

/// What points up, turned a quarter at a time (y down).
fn turned([u, v]: Twips, direction: PadControl) -> Twips {
    match direction {
        PadControl::Right => [-v, u],
        PadControl::Down => [-u, -v],
        PadControl::Left => [v, -u],
        _ => [u, v],
    }
}

const DIRECTIONS: [PadControl; 4] = [PadControl::Up, PadControl::Right, PadControl::Down, PadControl::Left];

/// The left grip's tag and the left stick pushed in the `pressed` directions: what is white, what is
/// black on it, and the dim arrows of the directions that are not meant, where there are several.
fn grip_and_stick(pressed: &[PadControl], glyphs: &HashMap<char, Glyph>) -> Option<[Vec<Contour<Twips>>; 3]> {
    let cell = f64::from(CELL_TWIPS);
    let x = CELL_MIDDLE[0];
    let [tag, stick] = [GRIP_TAG[1] / 2.0 * cell, GRIP_STICK[0] * cell].map(|y| [x, y]);
    let arrow = |direction: PadControl| {
        let [half, near, far] = [GRIP_ARROW[0] / 2.0, GRIP_ARROW[1], GRIP_ARROW[2]].map(|share| share * cell);
        let corners = [[-half, -near], [0.0, -far], [half, -near]].map(|corner| turned(corner, direction));
        polygon(&corners.map(|[u, v]| [stick[0] + u, stick[1] + v]), true)
    };
    let text = |text: &str, [x, y]: Twips, height: f64| {
        // As wide as it gets at that height.
        let half = height * cell / 2.0;
        lettering(text, glyphs, [x - 3.0 * half, y - half, x + 3.0 * half, y + half]).map(|letters| letters.concat())
    };
    let mut white = vec![
        rounded_box(tag, GRIP_TAG.map(|share| share * cell / 2.0), GRIP_CORNER * cell),
        circle(stick, GRIP_STICK[1] * cell, true),
    ];
    white.extend(pressed.iter().map(|&direction| arrow(direction)));
    let mut black = text("LG", tag, GRIP_LETTERS[0])?;
    black.extend(text("L", stick, GRIP_LETTERS[1])?);
    let others = DIRECTIONS.into_iter().filter(|direction| pressed.len() > 1 && !pressed.contains(direction));
    Some([white, black, others.map(arrow).collect()])
}

/// The direction pad's arrow for `direction` round `middle`, in a cell
/// `cell` across: an arm pointing at the T.
fn arrow(middle: Twips, cell: f64, direction: PadControl) -> Contour<Twips> {
    let (reach, half, gap) = (DPAD_REACH * cell, DPAD_WIDTH * cell / 2.0, DPAD_GAP * cell);
    let up = [
        [-half, -reach],
        [half, -reach],
        [half, -gap - half],
        [0.0, -gap],
        [-half, -gap - half],
    ];
    polygon(
        &up.map(|point| {
            let [u, v] = turned(point, direction);
            [middle[0] + u, middle[1] + v]
        }),
        true,
    )
}

/// The new bodies of one icon's shapes, back to front; `None` when the icon
/// keeps its picture.
fn redrawn(
    movie: &Movie,
    redraw: Redraw,
    shapes: &[u16],
    glyphs: &HashMap<char, Glyph>,
    stick_disc: Option<f64>,
) -> Option<Vec<ShapeBody>> {
    let [back, .., front] = *shapes else {
        return None;
    };
    let (_, rgba) = look(movie, front)?;
    let between = || {
        shapes[1..shapes.len() - 1]
            .iter()
            .map(|&shape| gfx::shape(shape, rgba, &[]))
            .collect::<Option<Vec<_>>>()
    };
    Some(match redraw {
        Redraw::Grip(text) => {
            return playstation::redrawn(movie, PsRedraw::Bumper(text), shapes, glyphs, stick_disc);
        }
        Redraw::Dpad(pressed) if dpad() == DpadWith::LeftGrip => {
            let [white, black, dim] = grip_and_stick(pressed, glyphs)?;
            let mut bodies = vec![gfx::shape(back, WHITE, &rounded(&white))?];
            // The first shape between has the dim arrows, the others go.
            for (n, &shape) in shapes[1..shapes.len() - 1].iter().enumerate() {
                bodies.push(gfx::shape(shape, DPAD_IDLE, &rounded(if n == 0 { &dim } else { &[] }))?);
            }
            bodies.push(gfx::shape(front, BLACK, &rounded(&black))?);
            bodies
        }
        Redraw::Dpad(pressed) => {
            let cell = f64::from(CELL_TWIPS);
            let arrows = |on: bool| -> Vec<Contour<Twips>> {
                DIRECTIONS
                    .into_iter()
                    .filter(|direction| pressed.contains(direction) == on)
                    .map(|direction| arrow(CELL_MIDDLE, cell, direction))
                    .collect()
            };
            let [x, y] = CELL_MIDDLE;
            let half = DPAD_LETTER * cell / 2.0;
            let mut bright = arrows(true);
            bright
                .extend(lettering(if dpad() == DpadWith::RightStick { "R" } else { "T" }, glyphs, [x - half, y - half, x + half, y + half])?.concat());
            let mut bodies = vec![gfx::shape(back, DPAD_IDLE, &rounded(&arrows(false)))?];
            bodies.extend(between()?);
            bodies.push(gfx::shape(front, DPAD_PRESSED, &rounded(&bright))?);
            bodies
        }
    })
}

/// `movie` with Touch controllers' buttons in the known icons, the
/// lettering drawn with `glyph`'s outlines.
#[cfg_attr(
    not(any(windows, test)),
    expect(dead_code, reason = "only the Windows hook draws the buttons")
)]
pub(crate) fn quest(
    movie: &[u8],
    glyph: &dyn Fn(char) -> Option<Glyph>,
) -> Result<Vec<u8>, Refusal> {
    let Icons { movie, icons } = read_icons(movie)?;
    let glyphs: HashMap<char, Glyph> = "LGRT"
        .chars()
        .filter_map(|character| Some((character, glyph(character)?)))
        .collect();
    // The plain disc of the sticks' own icons, for the grips' tags.
    let stick_disc = icons
        .iter()
        .find(|(number, _)| {
            controls(*number).is_some_and(|controls| {
                controls.len() == 4 && controls.contains(&PadControl::LeftStickUp)
            })
        })
        .and_then(|(_, shapes)| look(&movie, *shapes.first()?))
        .map(|(room, _)| (room[2] - room[0]).min(room[3] - room[1]));
    let bodies: Vec<ShapeBody> = icons
        .iter()
        .filter_map(|(number, shapes)| {
            let redraw = redraw(controls(*number)?)?;
            // `tracing` is a Windows-only dependency of this crate, so the log is too.
            #[cfg(windows)]
            {
                let colour = |shape: Option<&u16>| {
                    shape
                        .and_then(|&shape| look(&movie, shape))
                        .map(|(_, rgba)| rgba)
                };
                tracing::info!(
                    icon = number,
                    ?redraw,
                    shapes = shapes.len(),
                    back = ?colour(shapes.first()),
                    front = ?colour(shapes.last()),
                    "prompts: Quest icon"
                );
            }
            redrawn(&movie, redraw, shapes, &glyphs, stick_disc)
        })
        .flatten()
        .collect();
    if bodies.is_empty() {
        return Err(Refusal::NothingDrawn);
    }
    movie.replace_shapes(&bodies).ok_or(Refusal::Unreadable)
}

/// `movie` with a face in place of the button for eating and drinking: dark around it, white, and
/// its eyes and the open mouth.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only the Windows hook draws it"))]
pub(crate) fn face(movie: &[u8]) -> Result<Vec<u8>, Refusal> {
    let Icons { movie, icons } = read_icons(movie)?;
    let (_, shapes) = icons.iter().find(|(number, _)| controls(*number) == Some(&[PadControl::RightShoulder][..])).ok_or(Refusal::NothingDrawn)?;
    let [back, between @ .., front] = &shapes[..] else { return Err(Refusal::NothingDrawn) };
    let cell = f64::from(CELL_TWIPS);
    let at = |x: f64, y: f64, radius: f64| circle([CELL_MIDDLE[0] + x * cell, CELL_MIDDLE[1] + y * cell], radius * cell, true);
    let head = rounded(&[at(0.0, 0.0, 0.38)]);
    let around = rounded(&[at(0.0, 0.0, 0.43)]);
    let features = rounded(&[at(-0.14, -0.09, 0.055), at(0.14, -0.09, 0.055), at(0.0, 0.15, 0.115)]);
    let mut bodies = vec![if between.is_empty() { gfx::shape(*back, WHITE, &head) } else { gfx::shape(*back, BLACK, &around) }];
    bodies.extend(between.iter().enumerate().map(|(n, &shape)| gfx::shape(shape, WHITE, if n == 0 { &head } else { &[] })));
    bodies.push(gfx::shape(*front, BLACK, &features));
    let bodies: Vec<ShapeBody> = bodies.into_iter().collect::<Option<_>>().ok_or(Refusal::Unreadable)?;
    movie.replace_shapes(&bodies).ok_or(Refusal::Unreadable)
}

#[cfg(test)]
mod tests {
    use larp_core::pad::PadControl;
    use larp_formats::gfx::{self, Contour, Edge, Movie, Point};

    use super::super::fixtures::{icon_movie, known_icons};
    use super::super::{Glyph, ICONS, Refusal, controls};
    use super::{CELL_MIDDLE, Redraw, arrow, grip_and_stick, quest, redraw};

    /// A glyph of one square, for every character.
    fn square(_: char) -> Option<Glyph> {
        Some(Glyph {
            contours: vec![Contour {
                start: [0.0, 0.0],
                edges: vec![
                    Edge::Line([0.0, 0.7]),
                    Edge::Line([0.6, 0.7]),
                    Edge::Line([0.6, 0.0]),
                    Edge::Line([0.0, 0.0]),
                ],
            }],
            advance_ems: 0.7,
        })
    }

    /// A shape of one rectangle in one colour.
    fn solid(id: u16, rgba: [u8; 4], [left, top, right, bottom]: [i32; 4]) -> gfx::ShapeBody {
        let point = |x, y| Point { x, y };
        let rectangle = Contour {
            start: point(left, top),
            edges: [
                point(right, top),
                point(right, bottom),
                point(left, bottom),
                point(left, top),
            ]
            .into_iter()
            .map(Edge::Line)
            .collect(),
        };
        gfx::shape(id, rgba, &[rectangle]).unwrap()
    }

    /// The known icons, each a white disc, a grey ring and a coloured
    /// letter.
    fn title_like() -> Vec<u8> {
        let icons = known_icons();
        let movie = icon_movie(&icons);
        let parsed = Movie::parse(&movie).unwrap();
        let bodies: Vec<_> = icons
            .iter()
            .flat_map(|(_, shapes)| {
                [
                    solid(shapes[0], [0xFF; 4], [100, 100, 1180, 1180]),
                    solid(shapes[1], [0x50, 0x50, 0x50, 0xFF], [150, 150, 1130, 1130]),
                    solid(shapes[2], [0x10, 0xC0, 0x10, 0xFF], [450, 400, 830, 880]),
                ]
            })
            .collect();
        parsed.replace_shapes(&bodies).unwrap()
    }

    fn number_of(wanted: PadControl) -> u32 {
        ICONS
            .iter()
            .find(|(_, controls)| *controls == [wanted])
            .unwrap()
            .0
    }

    fn front(wanted: PadControl) -> u16 {
        100 * u16::try_from(number_of(wanted)).unwrap() + 2
    }

    fn look(movie: &[u8], id: u16) -> Option<gfx::ShapeLook> {
        Movie::parse(movie).unwrap().shape_look(id)
    }

    #[test]
    fn only_the_controls_touch_lacks_or_colours_differently_are_redrawn() {
        use PadControl as C;
        assert_eq!(redraw(&[C::LeftShoulder]), Some(Redraw::Grip("LG")));
        assert_eq!(redraw(&[C::RightShoulder]), Some(Redraw::Grip("RG")));
        for kept in [
            C::A,
            C::B,
            C::X,
            C::Y,
            C::LeftTrigger,
            C::RightTrigger,
            C::LeftStick,
            C::RightStick,
            C::Menu,
            C::View,
        ] {
            let controls: &'static [PadControl] = Box::leak(Box::new([kept]));
            assert_eq!(redraw(controls), None, "{kept:?}");
        }
        assert!(matches!(redraw(&[C::Up, C::Down]), Some(Redraw::Dpad(_))));
    }

    #[test]
    fn the_controls_touch_shares_keep_their_pictures() {
        let movie = title_like();
        let redrawn = quest(&movie, &square).unwrap();
        for kept in [
            PadControl::A,
            PadControl::B,
            PadControl::X,
            PadControl::Y,
            PadControl::LeftTrigger,
            PadControl::Menu,
            PadControl::View,
        ] {
            let id = front(kept);
            assert_eq!(look(&redrawn, id), look(&movie, id), "{kept:?}");
        }
        for grip in [PadControl::LeftShoulder, PadControl::RightShoulder] {
            let id = front(grip);
            assert_ne!(look(&redrawn, id), look(&movie, id), "{grip:?}");
        }
    }

    #[test]
    fn the_pad_is_drawn_inside_the_cell() {
        let movie = title_like();
        let redrawn = quest(&movie, &square).unwrap();
        for id in [100 * 8 + 2, 100 * 4 + 2] {
            let shape = look(&redrawn, id).unwrap();
            assert!(shape.low.x >= 0 && shape.low.y >= 0, "{id}");
            assert!(shape.high.x <= 1280 && shape.high.y <= 1280, "{id}");
            assert_ne!(Some(shape), look(&movie, id), "{id}");
        }
    }

    #[test]
    fn the_arrows_leave_room_for_the_t() {
        let cell = 1280.0;
        for direction in [
            PadControl::Up,
            PadControl::Right,
            PadControl::Down,
            PadControl::Left,
        ] {
            let nearest = arrow(CELL_MIDDLE, cell, direction)
                .points()
                .map(|[x, y]| (x - CELL_MIDDLE[0]).hypot(y - CELL_MIDDLE[1]))
                .fold(f64::MAX, f64::min);
            assert!(nearest > 0.12 * cell * 1.4, "{direction:?}: {nearest}");
        }
    }

    #[test]
    fn the_left_grip_s_tag_the_stick_and_its_arrows_have_room() {
        let glyphs = "LG".chars().map(|c| (c, square(c).unwrap())).collect();
        let bounds = |contours: &[Contour<[f64; 2]>]| {
            let points = contours.iter().flat_map(Contour::points);
            points.fold([f64::MAX, f64::MAX, f64::MIN, f64::MIN], |[l, t, r, b], [x, y]| [l.min(x), t.min(y), r.max(x), b.max(y)])
        };
        let all = [PadControl::Up, PadControl::Down, PadControl::Left, PadControl::Right];
        for (pressed, dim) in [(&all[..1], 0), (&all[1..2], 0), (&all[2..3], 0), (&all[3..], 0), (&all[..2], 2), (&all[2..], 2), (&all[..], 0)] {
            let [white, black, others] = grip_and_stick(pressed, &glyphs).unwrap();
            assert_eq!((white.len(), black.len(), others.len()), (2 + pressed.len(), 3, dim), "{pressed:?}");
            let [left, top, right, bottom] = bounds(&white);
            assert!(left >= 0.0 && top >= 0.0 && right <= 1280.0 && bottom <= 1280.0, "{pressed:?}");
            // Nothing white touches another: overlapping outlines would leave holes.
            let [tag, stick] = [&white[..1], &white[1..2]].map(bounds);
            assert!(white[2..].iter().chain(&others).all(|arrow| bounds(std::slice::from_ref(arrow))[1] > tag[3]) && stick[1] > tag[3]);
            // The letters stay on the tag and on the stick.
            let [grip, letter] = [&black[..2], &black[2..]].map(bounds);
            assert!(grip[0] > tag[0] && grip[1] > tag[1] && grip[2] < tag[2] && grip[3] < tag[3]);
            assert!(letter[1] > stick[1] && letter[3] < stick[3]);
        }
        // Each arrow points its own way.
        let at = |direction| bounds(&grip_and_stick(&[direction], &glyphs).unwrap()[0][2..]);
        let middle = [CELL_MIDDLE[0], 0.675 * 1280.0];
        assert!(at(PadControl::Up)[3] < middle[1] && at(PadControl::Down)[1] > middle[1]);
        assert!(at(PadControl::Left)[2] < middle[0] && at(PadControl::Right)[0] > middle[0]);
    }

    #[test]
    fn a_movie_that_is_not_the_icon_movie_is_refused() {
        assert!(matches!(
            quest(b"GFX", &square),
            Err(Refusal::NotIconMovie | Refusal::Unreadable)
        ));
        assert!(controls(30).is_some());
    }
}
