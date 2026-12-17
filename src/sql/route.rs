//! Trazado de las líneas del diagrama: de una fila de una tabla a una fila de otra,
//! con tramos solo horizontales y verticales.

/// Una tarjeta del diagrama y la fila que une. `row_y` es el centro de la fila,
/// medido desde el borde superior de la tarjeta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Card {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub row_y: f32,
}

/// Tramo recto con el que sale y entra cada línea.
const STUB: f32 = 24.0;

/// Puntos de la línea de `from` a `to`. Sale por el lado de `from` más cercano a
/// `to`, va 24 px recto, hace codo y entra por el lado de `to` que mira a `from`.
/// Si las tarjetas están casi en la misma columna, sale y entra por la derecha.
pub fn route(from: Card, to: Card) -> Vec<(f32, f32)> {
    let centre = |c: &Card| c.x + c.w / 2.0;
    let (out, into) = if (centre(&to) - centre(&from)).abs() < from.w / 2.0 {
        (1.0, 1.0)
    } else if centre(&to) > centre(&from) {
        (1.0, -1.0)
    } else {
        (-1.0, 1.0)
    };
    let side = |c: &Card, dir: f32| if dir > 0.0 { c.x + c.w } else { c.x };
    let start = (side(&from, out), from.y + from.row_y);
    let end = (side(&to, into), to.y + to.row_y);
    let a = start.0 + out * STUB;
    let b = end.0 + into * STUB;
    // Con las dos salidas hacia el mismo lado, el codo va por fuera de ambas.
    let mid = if out == into {
        if out > 0.0 { a.max(b) } else { a.min(b) }
    } else {
        (a + b) / 2.0
    };
    let mut points = vec![
        start,
        (a, start.1),
        (mid, start.1),
        (mid, end.1),
        (b, end.1),
        end,
    ];
    points.dedup();
    // Quita los puntos que quedan en medio de un tramo recto.
    let mut i = 1;
    while i + 1 < points.len() {
        let (p, q, r) = (points[i - 1], points[i], points[i + 1]);
        if (p.0 == q.0 && q.0 == r.0) || (p.1 == q.1 && q.1 == r.1) {
            points.remove(i);
        } else {
            i += 1;
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(x: f32, y: f32) -> Card {
        Card {
            x,
            y,
            w: 260.0,
            row_y: 50.0,
        }
    }

    #[test]
    fn routes_leave_toward_the_target() {
        let right = route(card(0.0, 0.0), card(600.0, 100.0));
        assert!(right[1].0 > right[0].0, "hacia +x: {right:?}");
        assert_eq!(right[0].0, 260.0);
        let left = route(card(600.0, 0.0), card(0.0, 400.0));
        assert!(left[1].0 < left[0].0, "hacia −x: {left:?}");
        assert_eq!(left[0].0, 600.0);
        assert_eq!(
            left.last().unwrap().0,
            260.0,
            "entra por la derecha de la otra"
        );
    }

    #[test]
    fn routes_are_orthogonal() {
        let cases = [
            (card(0.0, 0.0), card(600.0, 100.0)),
            (card(600.0, 0.0), card(0.0, 400.0)),
            (card(0.0, 0.0), card(40.0, 500.0)),
            (card(0.0, 0.0), card(280.0, -300.0)),
        ];
        for (a, b) in cases {
            let points = route(a, b);
            assert!(points.len() >= 2);
            for pair in points.windows(2) {
                let (p, q) = (pair[0], pair[1]);
                assert!(p.0 == q.0 || p.1 == q.1, "tramo oblicuo {p:?} → {q:?}");
            }
        }
    }

    #[test]
    fn routes_end_at_the_row_centres() {
        let a = Card {
            x: 0.0,
            y: 10.0,
            w: 260.0,
            row_y: 78.0,
        };
        let b = Card {
            x: 500.0,
            y: 300.0,
            w: 260.0,
            row_y: 22.0,
        };
        let points = route(a, b);
        assert_eq!(points[0], (260.0, 88.0));
        assert_eq!(*points.last().unwrap(), (500.0, 322.0));
        let stacked = route(a, Card { x: 20.0, ..b });
        assert_eq!(stacked[0].0, 260.0);
        assert_eq!(
            stacked.last().unwrap().0,
            280.0,
            "misma columna: por la derecha"
        );
    }
}
