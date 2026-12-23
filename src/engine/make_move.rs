//! # Module: `make_move`
//!
//! This module serves as the **Physics Engine** and **Rules Arbiter** of the chess engine.
//! While the move generator suggests potential "pseudo-legal" actions, `make_move` is
//! responsible for executing those moves, updating the global state, and ultimately
//! filtering out illegal positions.
//!
//! ## Core Responsibilities
//!
//! ### 1. Threat Detection ([`is_square_attacked`])
//! Acts as the engine's "Security System." It determines if a specific square is
//! currently under fire by the opponent.
//! * **Efficiency:** It utilizes a high-speed King-distance heuristic (Chebyshev distance)
//!   before falling back to standard move generation for other piece types.
//! * **Logic:** $distance = \max(|sq_{rank} - king_{rank}|, |sq_{file} - king_{file}|)$.
//!
//! ### 2. State Mutation ([`apply_move`])
//! The primary state machine. It surgically alters bitboards to reflect a move's
//! impact on the board.
//! * **Atomic Actions:** Handles piece displacement, regular captures, and resets
//!   ephemeral states like the en passant square.
//! * **Special Rules:** Contains the complex logic for **En Passant** (removing
//!   the ghost pawn), **Pawn Promotion** (currently defaulting to Queen), and
//!   **Castling** (synchronizing the King and Rook movement).
//! * **Persistent State:** Updates castling rights whenever a King or Rook moves
//!   (or is captured), ensuring rules are strictly followed throughout the game.
//!
//! ### 3. Legality Filtering ([`generate_legal_moves`])
//! The bridge between "maybe" and "yes." It converts pseudo-legal moves into
//! strictly legal ones.
//! * **The Trial-and-Error Method:** For every generated move, the engine
//!   clones the board, applies the move, and checks if the King is left in a state
//!   of check.
//! * **The Filter:** If the King is safe, the move is validated and added to the
//!   final move list.
//!
//! ---
//!
//! ## Implementation Philosophy
//!
//! > **Safety over Speed:** This module currently uses a "Clone-and-Apply" strategy.
//! > While this is computationally more expensive than an "Undo/Unmake" system,
//! > it prevents subtle state-corruption bugs that frequently plague complex
//! > chess engines.
//!
//! * **Bitwise Masking:** All updates are performed using 64-bit masks, allowing
//!   for $O(1)$ updates to piece positions.
//! * **Defensive Programming:** Includes validation checks to ensure squares
//!   remain within the 0-63 range, preventing runtime panics during deep searches.

use crate::engine::board::{Bitboards, Color, PieceType};
use crate::engine::movegen::Move;

const FILE_A: u64 = 0x0101010101010101;
const FILE_B: u64 = 0x0202020202020202;
const FILE_G: u64 = 0x4040404040404040;
const FILE_H: u64 = 0x8080808080808080;
/// Determines if a specific square is under attack by a given side.
///
/// This is a fundamental utility for move validation, particularly for:
/// * **Check Detection:** Is the King's square attacked?
/// * **Castling Legality:** Are the squares the King passes through attacked?
/// * **Illegal Moves:** Does a move leave the King in check?
///
/// # Arguments
///
/// * `board` - A reference to the current [`Bitboards`] state.
/// * `sq` - The bit index (0-63) of the square to verify.
/// * `color` - The color of the side *being attacked* (the function will
///   check if the *opposite* color is attacking this square).
///
/// # Returns
///
/// Returns `true` if any enemy piece can legally (pseudo-legally) capture
/// on the target square.
///
/// # Implementation Details
///
/// 1. **Enemy Identification:** Swaps the input `color` to find the attacking side.
/// 2. **Bitboard Iteration:** Loops through all enemy piece types (excluding the King).
///    For each piece found via bit-scanning (`trailing_zeros`), it generates
///    pseudo-legal moves and checks if the `to` square matches `sq`.
/// 3. **King Heuristic:** Since using a full move generator for the King can be
///    heavy, it uses a manual distance check. If the enemy King is exactly one
///    square away (calculated via Chebyshev distance), the square is attacked.
pub fn is_square_attacked(board: &Bitboards, sq: u8, color: Color) -> bool {
    if !is_valid_square(sq) {
        return false;
    }

    let enemy_color = match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    };
    let enemy_boards = &board.boards[enemy_color as usize];
    let sq_bit = 1u64 << sq;

    // 1. Pawn attacks (diagonal only — straight pawn pushes never attack, empty diagonals do)
    let enemy_pawns = enemy_boards[PieceType::Pawn as usize];
    let pawn_attacks = match enemy_color {
        Color::White => ((enemy_pawns & !FILE_H) << 9) | ((enemy_pawns & !FILE_A) << 7),
        Color::Black => ((enemy_pawns & !FILE_A) >> 9) | ((enemy_pawns & !FILE_H) >> 7),
    };
    if (pawn_attacks & sq_bit) != 0 {
        return true;
    }

    // 2. Knight attacks
    let enemy_knights = enemy_boards[PieceType::Knight as usize];
    let knight_attacks = ((sq_bit & !FILE_H) << 17)
        | ((sq_bit & !FILE_A) << 15)
        | ((sq_bit & !(FILE_G | FILE_H)) << 10)
        | ((sq_bit & !(FILE_A | FILE_B)) << 6)
        | ((sq_bit & !FILE_A) >> 17)
        | ((sq_bit & !FILE_H) >> 15)
        | ((sq_bit & !(FILE_A | FILE_B)) >> 10)
        | ((sq_bit & !(FILE_G | FILE_H)) >> 6);
    if (knight_attacks & enemy_knights) != 0 {
        return true;
    }

    // 3. King attacks via exact Chebyshev distance max(|rank1 - rank2|, |file1 - file2|) == 1
    let mut king_bb = enemy_boards[PieceType::King as usize];
    while king_bb != 0 {
        let king_sq = king_bb.trailing_zeros() as u8;
        king_bb &= king_bb - 1;
        let rank_diff = ((sq / 8) as i8 - (king_sq / 8) as i8).abs();
        let file_diff = ((sq % 8) as i8 - (king_sq % 8) as i8).abs();
        if rank_diff.max(file_diff) == 1 {
            return true;
        }
    }

    // 4. Sliding attacks (Rooks, Bishops, Queens)
    let all_occupied = board.boards[0].iter().fold(0u64, |acc, &b| acc | b)
        | board.boards[1].iter().fold(0u64, |acc, &b| acc | b);
    let rank = (sq / 8) as i8;
    let file = (sq % 8) as i8;

    // Orthogonal rays: Rook or Queen
    let enemy_orth = enemy_boards[PieceType::Rook as usize] | enemy_boards[PieceType::Queen as usize];
    if enemy_orth != 0 {
        for (dr, df) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let mut r = rank + dr;
            let mut f = file + df;
            while (0..8).contains(&r) && (0..8).contains(&f) {
                let target_bit = 1u64 << (r * 8 + f);
                if (enemy_orth & target_bit) != 0 {
                    return true;
                }
                if (all_occupied & target_bit) != 0 {
                    break;
                }
                r += dr;
                f += df;
            }
        }
    }

    // Diagonal rays: Bishop or Queen
    let enemy_diag = enemy_boards[PieceType::Bishop as usize] | enemy_boards[PieceType::Queen as usize];
    if enemy_diag != 0 {
        for (dr, df) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let mut r = rank + dr;
            let mut f = file + df;
            while (0..8).contains(&r) && (0..8).contains(&f) {
                let target_bit = 1u64 << (r * 8 + f);
                if (enemy_diag & target_bit) != 0 {
                    return true;
                }
                if (all_occupied & target_bit) != 0 {
                    break;
                }
                r += dr;
                f += df;
            }
        }
    }

    false
}

/// Validates that a square index falls within the legal 0-63 range.
///
/// This is a low-level safety check used primarily by [`apply_move`] to prevent
/// out-of-bounds indexing before performing bitwise shifts.
///
/// # Arguments
///
/// * `sq` - The bit index to check.
///
/// # Returns
///
/// Returns `true` if the square is between 0 and 63 (inclusive),
/// `false` otherwise.
///
/// # Why This Matters
///
/// Since bitboards are `u64` integers, shifting a 1 by more than 63 bits
/// results in undefined behavior or a panic in Rust (in debug mode). This
/// function ensures the engine remains "panic-proof" during high-speed searches.
fn is_valid_square(sq: u8) -> bool {
    sq < 64
}

/// Checks if the King of the specified color is currently in check.
///
/// This function acts as the high-level "Checkmate/Stalemate" precursor. It
/// locates the King on the board and queries the [`is_square_attacked`]
/// function to see if the opponent has a direct line of fire to that square.
///
/// # Arguments
///
/// * `board` - A reference to the current [`Bitboards`] state.
/// * `color` - The side whose King we are checking (e.g., `Color::White`
///   checks if the White King is in check).
///
/// # Returns
///
/// Returns `true` if the King is under attack, `false` otherwise. If no
/// King is found on the board (an invalid state in standard chess),
/// it returns `false`.
///
/// # Implementation Details
///
/// * **King Retrieval:** Accesses the King bitboard using the color index (0 for White,
///   1 for Black) and the King piece index (5).
/// * **Square Mapping:** Converts the bitboard into a vector of indices. Since
///   there is only one King, it extracts the first element as the target square.
/// * **Attack Verification:** delegates the heavy lifting to `is_square_attacked`.
pub fn is_check(board: &Bitboards, color: Color) -> bool {
    let king_bb = board.boards[color as usize][PieceType::King as usize];
    if king_bb == 0 {
        return false;
    }
    let king_sq = king_bb.trailing_zeros() as u8;
    is_square_attacked(board, king_sq, color)
}

/// Executes a move on the provided bitboard state, updating all relevant board metadata.
///
/// This function is the core "state mutator" of the engine. It transforms a pseudo-legal
/// [`Move`] into a concrete change in the board's bitboards. It is designed to be
/// atomic; if the move involves multiple steps (like castling), they are all
/// handled within this single call.
///
/// # Arguments
///
/// * `board` - A mutable reference to the [`Bitboards`] state.
/// * `mv` - The [`Move`] struct containing source, destination, and metadata.
/// * `color` - The color of the side currently making the move.
///
/// # Special Move Handling
///
/// * **En Passant:** Detects moves into the `en_passant_square` and removes the
///   "ghost" pawn from the rank behind/ahead of the destination.
/// * **Castling:** Moves the corresponding Rook to its new position based on
///   hardcoded starting and destination squares.
/// * **Promotion:** Currently transforms any pawn reaching the final rank into
///   a Queen (promotion to other pieces is a future enhancement).
/// * **State Updates:** Automatically invalidates castling rights if a King or Rook
///   is moved or captured and calculates the next potential en passant square.
pub fn apply_move(board: &mut Bitboards, mv: &Move, color: Color) {
    let from_mask = 1u64 << mv.from;
    let to_mask = 1u64 << mv.to;

    if !is_valid_square(mv.from) || !is_valid_square(mv.to) {
        panic!("Invalid move: {:?}", mv);
    }
    // opponents color
    let enemy_color = match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    };

    // Handle en passant capture
    let mut is_en_passant = false;
    if mv.piece == PieceType::Pawn {
        if let Some(ep_sq) = board.en_passant_square {
            if mv.to == ep_sq {
                is_en_passant = true;
                let captured_pawn_sq = if color == Color::White {
                    ep_sq - 8
                } else {
                    ep_sq + 8
                };
                let captured_mask = 1u64 << captured_pawn_sq;
                board.boards[enemy_color as usize][PieceType::Pawn as usize] &= !captured_mask;
            }
        }
    }

    // Reset en passant square
    board.en_passant_square = None;

    // Remove piece from source square
    board.boards[color as usize][mv.piece as usize] &= !from_mask;

    // Handle regular captures
    let mut captured_any = is_en_passant;
    if !is_en_passant {
        for piece_type in 0..6 {
            if board.boards[enemy_color as usize][piece_type] & to_mask != 0 {
                board.boards[enemy_color as usize][piece_type] &= !to_mask;
                captured_any = true;
                break;
            }
        }
    }

    // Place piece at destination (handle promotion)
    if let Some(promo_piece) = mv.promotion {
        board.boards[color as usize][promo_piece as usize] |= to_mask;
    } else {
        board.boards[color as usize][mv.piece as usize] |= to_mask;
    }

    // Update halfmove clock and fullmove number
    if mv.piece == PieceType::Pawn || captured_any {
        board.halfmove_clock = 0;
    } else {
        board.halfmove_clock = board.halfmove_clock.saturating_add(1);
    }
    if color == Color::Black {
        board.fullmove_number = board.fullmove_number.max(1).saturating_add(1);
    }

    // Check if this pawn move creates a new en passant opportunity
    if mv.piece == PieceType::Pawn {
        let rank_diff = (mv.to as i8 - mv.from as i8).abs();
        if rank_diff == 16 {
            // Two-square pawn move
            board.en_passant_square = Some(if color == Color::White {
                mv.from + 8
            } else {
                mv.from - 8
            });
        }
    }

    // Castling
    if mv.is_castling {
        match (mv.from, mv.to) {
            (4, 6) => {
                // White kingside: e1→g1
                board.boards[Color::White as usize][PieceType::Rook as usize] &= !(1u64 << 7); // Remove rook from h1
                board.boards[Color::White as usize][PieceType::Rook as usize] |= 1u64 << 5; // Place rook on f1
            }
            (4, 2) => {
                // White queenside: e1→c1
                board.boards[Color::White as usize][PieceType::Rook as usize] &= !(1u64 << 0); // Remove rook from a1
                board.boards[Color::White as usize][PieceType::Rook as usize] |= 1u64 << 3; // Place rook on d1
            }
            (60, 62) => {
                // Black kingside: e8→g8
                board.boards[Color::Black as usize][PieceType::Rook as usize] &= !(1u64 << 63); // Remove rook from h8
                board.boards[Color::Black as usize][PieceType::Rook as usize] |= 1u64 << 61; // Place rook on f8
            }
            (60, 58) => {
                // Black queenside: e8→c8
                board.boards[Color::Black as usize][PieceType::Rook as usize] &= !(1u64 << 56); // Remove rook from a8
                board.boards[Color::Black as usize][PieceType::Rook as usize] |= 1u64 << 59; // Place rook on d8
            }
            _ => {}
        }
    }
    //update castle rights when king moves
    if mv.piece == PieceType::King {
        if color == Color::White {
            board.white_kingside = false;
            board.white_queenside = false;
        } else {
            board.black_kingside = false;
            board.black_queenside = false
        }
    }
    // update castle rights when rook moves/is captured
    if mv.from == 0 || mv.to == 0 {
        board.white_queenside = false;
    }
    if mv.from == 7 || mv.to == 7 {
        board.white_kingside = false;
    }
    if mv.from == 56 || mv.to == 56 {
        board.black_queenside = false;
    }
    if mv.from == 63 || mv.to == 63 {
        board.black_kingside = false;
    }
}

/// Filters pseudo-legal moves to return a vector of strictly legal moves.
///
/// In chess, a move is only legal if it does not leave the player's own King
/// in check. This function performs the final "verification" by simulating
/// every potential move on a temporary board state.
///
/// # Arguments
///
/// * `board` - A reference to the current [`Bitboards`] state.
/// * `color` - The side for which to generate moves.
///
/// # Returns
///
/// A [`Vec<Move>`] containing only the moves that comply with the laws of chess.
///
/// # Implementation Strategy: Search-and-Verify
///
/// This function acts as the final arbiter using a three-step pipeline:
/// 1. **Generation:** Obtains all pseudo-legal moves (moves that match piece
///    movement rules but may ignore existing or resulting checks).
/// 2. **Simulation:** For each move, it creates a `clone` of the current board
///    and executes the move using [`apply_move`].
/// 3. **Validation:** Calls [`is_check`] on the resulting board state. If the
///    moving side's King is safe, the move is pushed to the `legal_moves` vector.
pub fn generate_legal_moves(board: &Bitboards, color: Color) -> Vec<Move> {
    let mut legal_moves = Vec::new();

    for mv in Move::generate_moves_for_side(color, board) {
        let mut clone = board.clone();
        apply_move(&mut clone, &mv, color);
        if !is_check(&clone, color) {
            legal_moves.push(mv);
        }
    }

    legal_moves
}
