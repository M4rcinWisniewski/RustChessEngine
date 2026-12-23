use crate::engine::board::{Bitboards, Color};
use crate::engine::game_over::{self, GameOutcome};
use crate::engine::make_move::apply_move;
use crate::engine::movegen::Move;
use crate::engine::parse_fen;
use crate::engine::search;
use crate::opening_book::book::{self, MoveEntry};
use regex::Regex;
use std::collections::HashMap;
use std::io;

pub fn play_game(
    mut board: Bitboards,
    mut color_to_move: Color,
    user_color: Color,
    mut fen: String,
    book: &HashMap<String, HashMap<String, MoveEntry>>,
) {
    let re = Regex::new(r"^[a-h][1-8][a-h][1-8][qrbn]?$").unwrap();
    let mut move_count: u8 = 0;

    // Ensure `fen` is a complete 6-field FEN synchronized with `board`
    if fen.split_whitespace().count() < 4 {
        fen = parse_fen::board_to_fen(&board, color_to_move);
    }

    let mut position_counts: HashMap<String, u32> = HashMap::new();
    *position_counts.entry(book::book_key(&fen)).or_insert(0) += 1;

    loop {
        let rep_count = *position_counts.get(&book::book_key(&fen)).unwrap_or(&0);
        match game_over::check_game_outcome(&board, color_to_move, rep_count) {
            GameOutcome::Ongoing => {}
            GameOutcome::Checkmate { winner } => {
                println!("Checkmate! {:?} wins!", winner);
                break;
            }
            GameOutcome::Stalemate => {
                println!("Stalemate! Draw.");
                break;
            }
            GameOutcome::DrawFiftyMoveRule => {
                println!("Draw by 50-move rule.");
                break;
            }
            GameOutcome::DrawThreefoldRepetition => {
                println!("Draw by threefold repetition.");
                break;
            }
            GameOutcome::DrawInsufficientMaterial => {
                println!("Draw by insufficient material.");
                break;
            }
        }

        if color_to_move != user_color {
            // Engine's move
            let Some(mv) = search::best_move(&mut board, 5, color_to_move, &fen, book, move_count)
            else {
                break;
            };
            let prev_color = color_to_move;
            apply_move(&mut board, &mv, color_to_move);
            color_to_move = search::opposite(color_to_move);
            fen = parse_fen::board_to_fen(&board, color_to_move);
            *position_counts.entry(book::book_key(&fen)).or_insert(0) += 1;
            if prev_color == Color::Black {
                move_count = move_count.saturating_add(1);
            }
        } else {
            // User's move
            let mv = loop {
                let mut input = String::new();
                println!("Play your next move! Your color is {:?},", color_to_move);

                if io::stdin().read_line(&mut input).is_err() {
                    return;
                }
                let input = input.trim();
                if input.is_empty() {
                    return;
                }

                if !re.is_match(input) {
                    println!("'{}' is not a valid UCI format, please try again.", input);
                    continue;
                }

                match Move::uci_user_parser(input, &board, color_to_move) {
                    Some(mv) => {
                        println!("'{}' is a valid and legal move", input);
                        break mv;
                    }
                    None => {
                        println!(
                            "'{}' has correct format but is not legal here, try again.",
                            input
                        );
                        continue;
                    }
                }
            };

            let prev_color = color_to_move;
            apply_move(&mut board, &mv, color_to_move);
            color_to_move = search::opposite(color_to_move);
            fen = parse_fen::board_to_fen(&board, color_to_move);
            *position_counts.entry(book::book_key(&fen)).or_insert(0) += 1;
            if prev_color == Color::Black {
                move_count = move_count.saturating_add(1);
            }
        }
    }
}
