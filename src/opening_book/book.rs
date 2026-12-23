use crate::engine::board::{Bitboards, Color};
use crate::engine::make_move;
use crate::engine::movegen::Move;
use serde::Deserialize;
use std::collections::HashMap;

#[derive(Debug, Clone, Deserialize)]
pub struct MoveEntry {
    pub count: u32,
    pub piece: String,
}

/// Normalizes a FEN string into the 4-field opening-book key:
/// `<piece_placement> <side_to_move> <castling_rights> <en_passant_square>`.
pub fn book_key(fen: &str) -> String {
    fen.split_whitespace().take(4).collect::<Vec<_>>().join(" ")
}

/// Selects a UCI move from the opening book randomly, weighted by `count`.
/// Returns `None` if the position is absent or all weights are `0`.
pub fn get_uci_move(
    book: &HashMap<String, HashMap<String, MoveEntry>>,
    fen: &str,
) -> Option<String> {
    let key = book_key(fen);
    if let Some(moves) = book.get(&key) {
        let total: u32 = moves.values().map(|entry| entry.count).sum();
        if total == 0 {
            return None;
        }
        let mut rng = rand::rng();
        let mut r = rand::Rng::random_range(&mut rng, 0..total);

        for (mv, entry) in moves {
            if entry.count == 0 {
                continue;
            }
            if r < entry.count {
                return Some(mv.clone());
            }
            r -= entry.count;
        }
    }
    None
}

/// Selects a weighted-random opening book move that is verified legal on `board` for `color`,
/// returning the exact [`Move`] (with accurate capture, castling, and promotion metadata).
pub fn opening(
    book: &HashMap<String, HashMap<String, MoveEntry>>,
    fen: &str,
    board: &Bitboards,
    color: Color,
) -> Option<Move> {
    let key = book_key(fen);
    let book_moves = book.get(&key)?;
    let legal_moves = make_move::generate_legal_moves(board, color);

    let candidates: Vec<(Move, u32)> = legal_moves
        .into_iter()
        .filter_map(|mv| {
            let uci = Move::move_to_uci(&mv);
            let entry = book_moves.get(&uci)?;
            if entry.count > 0 {
                Some((mv, entry.count))
            } else {
                None
            }
        })
        .collect();

    let total: u32 = candidates.iter().map(|(_, count)| *count).sum();
    if total == 0 {
        return None;
    }

    let mut rng = rand::rng();
    let mut r = rand::Rng::random_range(&mut rng, 0..total);
    for (mv, count) in candidates {
        if r < count {
            return Some(mv);
        }
        r -= count;
    }
    None
}
