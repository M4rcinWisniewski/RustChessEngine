use crate::engine::board::{Bitboards, Color};
use crate::engine::evaluation::evaluation;
use crate::engine::game_over;
use crate::engine::make_move;
use crate::engine::movegen::Move;
use crate::opening_book::book;
use indicatif::{ProgressBar, ProgressStyle};
use std::collections::HashMap;

pub const INF: i32 = 1_000_000;
pub const MATE_SCORE: i32 = 100_000;

pub fn opposite(color: Color) -> Color {
    match color {
        Color::White => Color::Black,
        Color::Black => Color::White,
    }
}

fn negamax(
    board: &Bitboards,
    depth: u32,
    ply: i32,
    color: Color,
    mut alpha: i32,
    beta: i32,
) -> i32 {
    // Check terminal checkmate / stalemate before depth == 0 so horizon mates & stalemates are never missed
    let moves = make_move::generate_legal_moves(board, color);
    if moves.is_empty() {
        return if make_move::is_check(board, color) {
            -MATE_SCORE + ply
        } else {
            0 // Stalemate
        };
    }

    if ply > 0 && (game_over::fifty_move_rule(board) || game_over::insufficient_material(board)) {
        return 0;
    }

    if depth == 0 {
        return evaluation(board, color);
    }

    let mut best = -INF;
    for mv in moves {
        let mut clone = board.clone();
        make_move::apply_move(&mut clone, &mv, color);

        // Flip alpha & beta, advance ply, and flip color
        let score = -negamax(&clone, depth - 1, ply + 1, opposite(color), -beta, -alpha);

        if score > best {
            best = score;
        }
        if score > alpha {
            alpha = score;
        }

        if alpha >= beta {
            break;
        }
    }

    best
}

/// Pure alpha-beta root search (without terminal UI side-effects), returning `(best_move, best_score)`.
pub fn search_best_move(board: &Bitboards, depth: u32, color: Color) -> Option<(Move, i32)> {
    let moves = make_move::generate_legal_moves(board, color);
    if moves.is_empty() {
        return None;
    }

    let mut alpha = -INF;
    let beta = INF;
    let mut best_score = -INF;
    let mut best_move_found = None;
    let child_depth = depth.saturating_sub(1);

    for mv in moves {
        let mut clone = board.clone();
        make_move::apply_move(&mut clone, &mv, color);
        let score = -negamax(&clone, child_depth, 1, opposite(color), -beta, -alpha);
        if score > best_score {
            best_score = score;
            best_move_found = Some(mv);
        }
        if score > alpha {
            alpha = score;
        }
        if score == MATE_SCORE - 1 {
            break;
        }
    }

    best_move_found.map(|mv| (mv, best_score))
}

pub fn best_move(
    board: &mut Bitboards,
    depth: u32,
    color: Color,
    fen: &str,
    book: &HashMap<String, HashMap<String, book::MoveEntry>>,
    move_count: u8,
) -> Option<Move> {
    let moves = make_move::generate_legal_moves(board, color);
    if moves.is_empty() {
        return None;
    }

    if move_count < 11 {
        println!("{}", fen);
        if let Some(opening_move) = book::opening(book, fen, board, color) {
            let mut board_clone = board.clone();
            make_move::apply_move(&mut board_clone, &opening_move, color);
            println!("Board before move:");
            Bitboards::render_board(board);
            println!("After move:");
            Bitboards::render_board(&board_clone);
            return Some(opening_move);
        }
    }

    // Search path
    let pb = ProgressBar::new_spinner();
    pb.set_style(ProgressStyle::with_template("{spinner} {msg}").unwrap());
    pb.enable_steady_tick(std::time::Duration::from_millis(100));
    pb.set_message("Evaluating position...");

    let mut alpha = -INF;
    let beta = INF;
    let mut best_score = -INF;
    let mut best_move_search = None;
    let child_depth = depth.saturating_sub(1);

    for mv in moves {
        let mut clone = board.clone();
        make_move::apply_move(&mut clone, &mv, color);
        let score = -negamax(&clone, child_depth, 1, opposite(color), -beta, -alpha);
        if score > best_score {
            best_score = score;
            best_move_search = Some(mv);
        }
        if score > alpha {
            alpha = score;
        }
        if score == MATE_SCORE - 1 {
            break;
        }
        pb.inc(1);
    }
    pb.finish_with_message("Search completed!");

    // Print board preview for chosen move
    if let Some(ref mv) = best_move_search {
        let mut board_clone = board.clone();
        make_move::apply_move(&mut board_clone, mv, color);
        println!("Board before move:");
        Bitboards::render_board(board);
        println!("After move:");
        Bitboards::render_board(&board_clone);
        println!("Engine's choice:");
        println!("{:?}", mv);
    }
    best_move_search
}
