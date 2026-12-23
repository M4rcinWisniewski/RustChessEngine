use crate::engine::board::{Bitboards, Color, PieceType};
use crate::engine::make_move::{self, is_check};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameOutcome {
    Ongoing,
    Checkmate { winner: Color },
    Stalemate,
    DrawFiftyMoveRule,
    DrawThreefoldRepetition,
    DrawInsufficientMaterial,
}

pub fn checkmate(board: &Bitboards, color: Color) -> bool {
    is_check(board, color) && make_move::generate_legal_moves(board, color).is_empty()
}

pub fn stalemate(board: &Bitboards, color: Color) -> bool {
    !is_check(board, color) && make_move::generate_legal_moves(board, color).is_empty()
}

pub fn fifty_move_rule(board: &Bitboards) -> bool {
    board.halfmove_clock >= 100
}

pub fn insufficient_material(board: &Bitboards) -> bool {
    let white = &board.boards[Color::White as usize];
    let black = &board.boards[Color::Black as usize];

    let major_or_pawns = white[PieceType::Pawn as usize]
        | black[PieceType::Pawn as usize]
        | white[PieceType::Rook as usize]
        | black[PieceType::Rook as usize]
        | white[PieceType::Queen as usize]
        | black[PieceType::Queen as usize];

    if major_or_pawns != 0 {
        return false;
    }

    let wn = white[PieceType::Knight as usize].count_ones();
    let bn = black[PieceType::Knight as usize].count_ones();
    let wb_bb = white[PieceType::Bishop as usize];
    let bb_bb = black[PieceType::Bishop as usize];
    let wb = wb_bb.count_ones();
    let bb = bb_bb.count_ones();

    let total_minors = wn + bn + wb + bb;
    if total_minors <= 1 {
        // K vs K, K+N vs K, or K+B vs K
        return true;
    }

    // K+B vs K+B with both bishops on the same square color
    if wn == 0 && bn == 0 && wb == 1 && bb == 1 {
        let w_sq = wb_bb.trailing_zeros();
        let b_sq = bb_bb.trailing_zeros();
        let w_color = ((w_sq / 8) + (w_sq % 8)) % 2;
        let b_color = ((b_sq / 8) + (b_sq % 8)) % 2;
        return w_color == b_color;
    }

    false
}

pub fn check_game_outcome(
    board: &Bitboards,
    color_to_move: Color,
    repetition_count: u32,
) -> GameOutcome {
    let legal_moves = make_move::generate_legal_moves(board, color_to_move);
    if legal_moves.is_empty() {
        return if is_check(board, color_to_move) {
            let winner = match color_to_move {
                Color::White => Color::Black,
                Color::Black => Color::White,
            };
            GameOutcome::Checkmate { winner }
        } else {
            GameOutcome::Stalemate
        };
    }

    if repetition_count >= 3 {
        return GameOutcome::DrawThreefoldRepetition;
    }
    if fifty_move_rule(board) {
        return GameOutcome::DrawFiftyMoveRule;
    }
    if insufficient_material(board) {
        return GameOutcome::DrawInsufficientMaterial;
    }

    GameOutcome::Ongoing
}
