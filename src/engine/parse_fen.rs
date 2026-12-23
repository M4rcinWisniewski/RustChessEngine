//! # Module: `parse_fen`
//!
//! This module serves as the **Rosetta Stone** of the engine. While the core bitboards
//! handle the "machine math" and the move generator provides the "muscles,"
//! `parse_fen` bridges the gap between human-readable chess notation and the
//! engine's internal 64-bit architecture.
//!
//! ## Core Responsibilities
//!
//! ### 1. Board Decompression ([`parse_fen`])
//! FEN strings are naturally compressed (using digits like `8` to represent empty rows).
//! This function "unfolds" that string into a flattened, 64-character map.
//! * **The "FEN Paradox":** FEN starts at Rank 8 (top), while internal bitboards start
//!   at Rank 1 (index 0). This module handles the vertical flip using functional
//!   iterators and `.rev()`.
//!
//!
//!
//! ### 2. Board Compression ([`flat_board_to_fen`])
//! The inverse of the parser. It takes the engine's internal 64-character representation
//! and "folds" it back into a standard FEN string using **Run-Length Encoding** //! (e.g., `....` becomes `4`). This allows the engine to "talk" to external GUIs
//! like **En Croissant**.
//!
//! ### 3. Metadata Extraction ([`side_to_move`])
//! Chess is more than just piece positions. This function extracts the **Active Color** //! field from the FEN string, ensuring the engine knows exactly whose turn it is
//! before starting a search.
//!
//!
//!
//! ### 4. Surgical Updates ([`update_fen`])
//! A high-level utility for performing "surgical strikes" on a board state. By expanding
//! a FEN into a 2D grid, moving a piece, and re-compressing it, this function allows
//! for board manipulation without touching low-level bitboard logic.
//!
//! ---
//!
//! ## Implementation Philosophy
//! This module prioritizes **Declarative Logic**. By replacing nested `for` loops with
//! Rust’s functional pipelines (`.split()`, `.map()`, `.rev()`), the code remains
//! immutable, easy to test, and resistant to "off-by-one" string parsing errors.

use crate::engine::board::{Bitboards, Color, PieceType};
use crate::engine::make_move;
use crate::engine::movegen::Move;

/// Transforms a FEN piece-placement string into a flattened 64-character board map.
///
/// This function expands FEN digits (representing empty squares) into periods (`.`)
/// and removes rank separators. It also reverses the rank order to align with
/// standard bitboard indexing (Rank 1 to Rank 8).
///
/// # Arguments
///
/// * `fen` - A full FEN string or just the piece-placement component.
///
/// # Returns
///
/// Returns a [`String`] of 64 characters where:
/// * Uppercase letters are White pieces.
/// * Lowercase letters are Black pieces.
/// * `.` represents an empty square.
///
/// # Implementation Details
///
/// Uses a functional approach with iterators:
/// 1. **Split:** Isolates the board part and individual ranks.
/// 2. **Map:** Converts digits like '3' into "..." via `to_digit` and `repeat`.
/// 3. **Reverse:** Uses `.rev()` because FEN starts at Rank 8, but internal
///    indexing typically starts at Rank 1 (index 0).
pub fn parse_fen(fen: &str) -> String {
    //replaced for loop with functional approach
    let ranks: Vec<String> = fen
        .split(' ')
        .next()
        .unwrap()
        .split('/')
        .map(|rank| {
            rank.chars()
                .map(|c| {
                    if let Some(count) = c.to_digit(10) {
                        ".".repeat(count as usize)
                    } else {
                        c.to_string()
                    }
                })
                .collect::<String>()
        })
        .rev()
        .collect();

    let board_representation = ranks.concat();
    board_representation
}

/// Converts a 64-character flat board string into a FEN piece-placement string.
///
/// This function compresses empty squares (represented by `.`) into digits and
/// inserts rank separators (`/`). It also reverses the rank order to ensure the
/// output follows the FEN standard (Rank 8 to Rank 1).
///
/// # Arguments
///
/// * `flat_board` - A 64-character string where each character represents a piece
///   or an empty square (`.`), ordered from Rank 1 to Rank 8.
///
/// # Returns
///
/// A [`String`] containing the compressed FEN representation of the board state.
///
/// # Implementation Details
///
/// * **Compression:** Iterates through the board, incrementing a counter for
///   consecutive empty squares and appending the count to the string when a
///   piece or rank boundary is encountered.
/// * **Rank Separation:** Inserts a `/` every 8 characters.
/// * **Coordinate Correction:** Splits the generated string by `/`, reverses
///   the resulting vector, and joins it back. This converts the internal
///   "bottom-up" storage (Rank 1-8) to the FEN "top-down" format (Rank 8-1).
pub fn flat_board_to_fen(flat_board: &str) -> String {
    let mut fen = String::new();
    let mut empty_count = 0;

    for (i, c) in flat_board.chars().enumerate() {
        if c == '.' {
            empty_count += 1;
        } else {
            if empty_count > 0 {
                fen.push_str(&empty_count.to_string());
                empty_count = 0;
            }
            fen.push(c);
        }

        if (i + 1) % 8 == 0 {
            if empty_count > 0 {
                fen.push_str(&empty_count.to_string());
                empty_count = 0;
            }
            if i != flat_board.len() - 1 {
                fen.push('/');
            }
        }
    }

    let mut ranks: Vec<&str> = fen.split('/').collect();
    ranks.reverse();
    ranks.join("/")
}

/// Parses a FEN string to determine which side is currently active (has the next move).
///
/// In the FEN standard, the second field (index 1) indicates the active color.
/// This function extracts that field and maps it to the internal [`Color`] enum.
///
/// # Arguments
///
/// * `fen` - A full FEN string (e.g., "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1").
///
/// # Returns
///
/// * `Some(Color::White)` if the field is "w".
/// * `Some(Color::Black)` if the field is "b".
/// * `None` if the FEN is malformed or the color field is invalid.
///
/// # FEN Structure Note
///
/// A FEN string contains six space-separated fields. This function targets the second:
/// `[Piece Placement] [Side to Move] [Castling Rights] [En Passant] [Halfmove] [Fullmove]`
pub fn side_to_move(fen: &str) -> Option<Color> {
    let fields: Vec<&str> = fen.split_whitespace().collect();
    if fields.len() < 2 {
        return None; // invalid FEN
    }
    match fields[1] {
        "w" => Some(Color::White),
        "b" => Some(Color::Black),
        _ => None, // invalid value
    }
}

/// Parses a full FEN string (4 to 6 fields) into a [`Bitboards`] state and active [`Color`].
///
/// Supported fields:
/// 1. Piece placement (8 `/` ranks, 64 squares)
/// 2. Active color (`w` or `b`)
/// 3. Castling availability (`KQkq` subset or `-`)
/// 4. En passant target square (`a1`..`h8` or `-`)
/// 5. Halfmove clock (optional, defaults to `0`)
/// 6. Fullmove number (optional, defaults to `1`)
pub fn parse_full_fen(fen: &str) -> Result<(Bitboards, Color), String> {
    let fields: Vec<&str> = fen.split_whitespace().collect();
    if fields.len() < 4 || fields.len() > 6 {
        return Err(format!(
            "Invalid FEN '{}': expected 4 to 6 fields, found {}",
            fen,
            fields.len()
        ));
    }

    let mut board = Bitboards {
        boards: [[0u64; 6]; 2],
        en_passant_square: None,
        white_kingside: false,
        white_queenside: false,
        black_kingside: false,
        black_queenside: false,
        halfmove_clock: 0,
        fullmove_number: 1,
    };

    // 1. Piece placement
    let ranks: Vec<&str> = fields[0].split('/').collect();
    if ranks.len() != 8 {
        return Err(format!(
            "Invalid FEN placement '{}': expected 8 ranks, found {}",
            fields[0],
            ranks.len()
        ));
    }

    for (fen_rank_idx, rank_str) in ranks.iter().enumerate() {
        let board_rank = 7 - fen_rank_idx; // FEN starts at rank 8 (index 7)
        let mut file: usize = 0;
        for c in rank_str.chars() {
            if let Some(empty) = c.to_digit(10) {
                if !(1..=8).contains(&empty) {
                    return Err(format!("Invalid digit '{}' in FEN placement", c));
                }
                file += empty as usize;
            } else {
                if file >= 8 {
                    return Err(format!("Rank '{}' in FEN exceeds 8 files", rank_str));
                }
                let color = if c.is_ascii_uppercase() {
                    Color::White
                } else if c.is_ascii_lowercase() {
                    Color::Black
                } else {
                    return Err(format!("Invalid character '{}' in FEN placement", c));
                };
                let piece = match c.to_ascii_lowercase() {
                    'p' => PieceType::Pawn,
                    'n' => PieceType::Knight,
                    'b' => PieceType::Bishop,
                    'r' => PieceType::Rook,
                    'q' => PieceType::Queen,
                    'k' => PieceType::King,
                    _ => return Err(format!("Invalid piece '{}' in FEN placement", c)),
                };
                let sq = (board_rank * 8 + file) as u8;
                Bitboards::add_piece(&mut board, color, piece, sq);
                file += 1;
            }
        }
        if file != 8 {
            return Err(format!(
                "Rank '{}' in FEN has {} files instead of 8",
                rank_str, file
            ));
        }
    }

    // 2. Side to move
    let color = match fields[1] {
        "w" => Color::White,
        "b" => Color::Black,
        other => return Err(format!("Invalid active color '{}' in FEN", other)),
    };

    // 3. Castling rights
    if fields[2] != "-" {
        for c in fields[2].chars() {
            match c {
                'K' => board.white_kingside = true,
                'Q' => board.white_queenside = true,
                'k' => board.black_kingside = true,
                'q' => board.black_queenside = true,
                _ => return Err(format!("Invalid castling flag '{}' in FEN", c)),
            }
        }
    }

    // 4. En passant target square
    if fields[3] != "-" {
        let bytes = fields[3].as_bytes();
        if bytes.len() != 2
            || !(b'a'..=b'h').contains(&bytes[0])
            || !(b'1'..=b'8').contains(&bytes[1])
        {
            return Err(format!("Invalid en passant square '{}' in FEN", fields[3]));
        }
        let sq = (bytes[1] - b'1') * 8 + (bytes[0] - b'a');
        board.en_passant_square = Some(sq);
    }

    // 5. Halfmove clock
    if fields.len() >= 5 {
        board.halfmove_clock = fields[4]
            .parse::<u32>()
            .map_err(|_| format!("Invalid halfmove clock '{}' in FEN", fields[4]))?;
    }

    // 6. Fullmove number
    if fields.len() >= 6 {
        let fm = fields[5]
            .parse::<u32>()
            .map_err(|_| format!("Invalid fullmove number '{}' in FEN", fields[5]))?;
        if fm == 0 {
            return Err("Fullmove number in FEN must be >= 1".to_string());
        }
        board.fullmove_number = fm;
    }

    Ok((board, color))
}

/// Converts a [`Bitboards`] state into a 64-character flat board string (`a1..h8`).
pub fn board_to_flat_board(board: &Bitboards) -> String {
    const CHARS: [[char; 6]; 2] = [
        ['P', 'N', 'B', 'R', 'Q', 'K'],
        ['p', 'n', 'b', 'r', 'q', 'k'],
    ];
    let mut cells = ['.'; 64];
    for color_idx in 0..2 {
        for piece_idx in 0..6 {
            let mut bb = board.boards[color_idx][piece_idx];
            while bb != 0 {
                let sq = bb.trailing_zeros() as usize;
                bb &= bb - 1;
                cells[sq] = CHARS[color_idx][piece_idx];
            }
        }
    }
    cells.iter().collect()
}

/// Serializes a [`Bitboards`] state and active [`Color`] into a full 6-field FEN string.
pub fn board_to_fen(board: &Bitboards, side_to_move: Color) -> String {
    let placement = flat_board_to_fen(&board_to_flat_board(board));
    let side = match side_to_move {
        Color::White => "w",
        Color::Black => "b",
    };

    let mut castling = String::new();
    if board.white_kingside {
        castling.push('K');
    }
    if board.white_queenside {
        castling.push('Q');
    }
    if board.black_kingside {
        castling.push('k');
    }
    if board.black_queenside {
        castling.push('q');
    }
    if castling.is_empty() {
        castling.push('-');
    }

    let ep = match board.en_passant_square {
        Some(sq) if sq < 64 => {
            let file = (b'a' + (sq % 8)) as char;
            let rank = (b'1' + (sq / 8)) as char;
            format!("{}{}", file, rank)
        }
        _ => "-".to_string(),
    };

    format!(
        "{} {} {} {} {} {}",
        placement,
        side,
        castling,
        ep,
        board.halfmove_clock,
        board.fullmove_number.max(1)
    )
}

/// Updates a FEN string after a move (supports both full 6-field FENs and 1-field piece-placement FENs).
///
/// Correctly handles special chess rules including castling rook movement,
/// en passant pawn removal, pawn promotion (e.g. `to = "a8n"` or default Queen),
/// and full FEN metadata updates (active color, castling rights, en passant square, clocks).
pub fn update_fen(from: &str, to: &str, fen: &str) -> String {
    let to_sq_str = &to[..2];
    let promo_char = to.chars().nth(2).map(|c| c.to_ascii_lowercase());

    // Full FEN (4-6 fields): update via engine state machine so all 6 fields stay synchronized
    if fen.split_whitespace().count() >= 4 {
        if let Ok((mut board, color)) = parse_full_fen(fen) {
            let uci = if let Some(p) = promo_char {
                format!("{}{}{}", from, to_sq_str, p)
            } else {
                format!("{}{}", from, to_sq_str)
            };

            // Try matching a legal move first (handles default 'q' if promotion char omitted)
            let mv_opt = Move::uci_user_parser(&uci, &board, color).or_else(|| {
                if promo_char.is_none() {
                    Move::uci_user_parser(&format!("{}q", uci), &board, color)
                } else {
                    None
                }
            });

            if let Some(mv) = mv_opt {
                make_move::apply_move(&mut board, &mv, color);
                let next_color = match color {
                    Color::White => Color::Black,
                    Color::Black => Color::White,
                };
                return board_to_fen(&board, next_color);
            }
        }
    }

    // Fallback / 1-field piece-placement FEN update (handles castling, en passant, and promotion)
    let board_part = fen.split_whitespace().next().unwrap();

    let mut board: Vec<Vec<char>> = board_part
        .split('/')
        .map(|rank| {
            let mut row = Vec::new();
            for c in rank.chars() {
                if let Some(d) = c.to_digit(10) {
                    for _ in 0..d {
                        row.push('.');
                    }
                } else {
                    row.push(c);
                }
            }
            row
        })
        .collect();

    let square_to_idx = |sq: &str| -> (usize, usize) {
        let file = (sq.as_bytes()[0] - b'a') as usize;
        let rank = (sq.as_bytes()[1] - b'1') as usize;
        (7 - rank, file)
    };

    let (from_row, from_col) = square_to_idx(from);
    let (to_row, to_col) = square_to_idx(to_sq_str);

    let piece = board[from_row][from_col];
    let target_was_empty = board[to_row][to_col] == '.';

    board[from_row][from_col] = '.';

    // En passant capture on 2D grid: pawn moves diagonally onto an empty square
    if (piece == 'P' || piece == 'p') && from_col != to_col && target_was_empty {
        board[from_row][to_col] = '.';
    }

    // Castling rook movement on 2D grid
    if piece == 'K' && from == "e1" && to_sq_str == "g1" {
        board[7][7] = '.';
        board[7][5] = 'R';
    } else if piece == 'K' && from == "e1" && to_sq_str == "c1" {
        board[7][0] = '.';
        board[7][3] = 'R';
    } else if piece == 'k' && from == "e8" && to_sq_str == "g8" {
        board[0][7] = '.';
        board[0][5] = 'r';
    } else if piece == 'k' && from == "e8" && to_sq_str == "c8" {
        board[0][0] = '.';
        board[0][3] = 'r';
    }

    // Promotion on 2D grid
    let placed_piece = if piece == 'P' && to_row == 0 {
        promo_char.unwrap_or('q').to_ascii_uppercase()
    } else if piece == 'p' && to_row == 7 {
        promo_char.unwrap_or('q').to_ascii_lowercase()
    } else {
        piece
    };
    board[to_row][to_col] = placed_piece;

    let mut new_fen_parts = Vec::new();
    for row in board {
        let mut row_str = String::new();
        let mut empty_count = 0;
        for c in row {
            if c == '.' {
                empty_count += 1;
            } else {
                if empty_count > 0 {
                    row_str.push_str(&empty_count.to_string());
                    empty_count = 0;
                }
                row_str.push(c);
            }
        }
        if empty_count > 0 {
            row_str.push_str(&empty_count.to_string());
        }
        new_fen_parts.push(row_str);
    }

    new_fen_parts.join("/")
}
