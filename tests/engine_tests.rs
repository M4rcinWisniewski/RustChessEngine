use rust_chess::engine::board::{Bitboards, Color, PieceType};
use rust_chess::engine::evaluation::evaluation;
use rust_chess::engine::game_over::{self, GameOutcome};
use rust_chess::engine::make_move::{apply_move, generate_legal_moves, is_square_attacked};
use rust_chess::engine::movegen::Move;
use rust_chess::engine::parse_fen::{board_to_fen, parse_full_fen, update_fen};
use rust_chess::engine::search::{self, MATE_SCORE};
use rust_chess::opening_book::book::{self, MoveEntry};
use std::collections::HashMap;

/// Vertically mirrors a board (`sq -> sq ^ 56`) and swaps White/Black pieces & metadata.
fn mirror_position(board: &Bitboards) -> Bitboards {
    let mut mirrored = Bitboards {
        boards: [[0u64; 6]; 2],
        en_passant_square: board.en_passant_square.map(|sq| sq ^ 56),
        white_kingside: board.black_kingside,
        white_queenside: board.black_queenside,
        black_kingside: board.white_kingside,
        black_queenside: board.white_queenside,
        halfmove_clock: board.halfmove_clock,
        fullmove_number: board.fullmove_number,
    };

    for color_idx in 0..2 {
        let target_color = 1 - color_idx;
        for piece_idx in 0..6 {
            let mut bb = board.boards[color_idx][piece_idx];
            while bb != 0 {
                let sq = bb.trailing_zeros() as u8;
                bb &= bb - 1;
                mirrored.boards[target_color][piece_idx] |= 1u64 << (sq ^ 56);
            }
        }
    }
    mirrored
}

#[test]
fn test_en_passant_generation_and_edge_guards() {
    // White EP from both c5 and e5 onto d6 (43)
    let (board, color) = parse_full_fen("4k3/8/8/2PpP3/8/8/8/4K3 w - d6 0 1").unwrap();
    let legal = generate_legal_moves(&board, color);
    let ep_moves: Vec<_> = legal.iter().filter(|m| m.to == 43).collect();
    assert_eq!(ep_moves.len(), 2);
    assert!(ep_moves.iter().all(|m| m.is_capture));

    // File-wrap guard: White pawn on a5 (32) must not wrap to h6 (47)
    let (wrap_board, _) = parse_full_fen("4k3/8/8/P6p/8/8/8/4K3 w - h6 0 1").unwrap();
    let a5_moves = Move::generate_moves_for_piece(32, PieceType::Pawn, Color::White, &wrap_board);
    assert!(a5_moves.iter().all(|m| m.to != 47));

    // Own double-push square guard: after White plays e2-e4 (ep = e3 = 20), White pawn on d2 (11) must not EP onto e3
    let (own_ep_board, _) = parse_full_fen("4k3/8/8/8/4P3/8/3P4/4K3 b - e3 0 1").unwrap();
    let d2_moves =
        Move::generate_moves_for_piece(11, PieceType::Pawn, Color::White, &own_ep_board);
    assert!(d2_moves.iter().all(|m| m.to != 20));
}

#[test]
fn test_pawn_attacks_exclude_pushes_and_include_empty_diagonals() {
    // Black pawn on e2 (12) directly in front of White king on e1 (4), White rook on h1 (7)
    let (board, _) = parse_full_fen("4k3/8/8/8/8/8/4p3/4K2R w K - 0 1").unwrap();

    // Straight push e2->e1 is NOT an attack
    assert!(!is_square_attacked(&board, 4, Color::White));
    // Diagonal squares d1 (3) and f1 (5) ARE attacked even though empty
    assert!(is_square_attacked(&board, 3, Color::White));
    assert!(is_square_attacked(&board, 5, Color::White));

    // White cannot castle kingside because f1 (5) is attacked by the pawn on e2
    let legal = generate_legal_moves(&board, Color::White);
    assert!(legal.iter().all(|m| !m.is_castling));
}

#[test]
fn test_king_attack_chebyshev_distance_no_wrap() {
    // Black king on h1 (7)
    let mut board = Bitboards::new();
    Bitboards::add_piece(&mut board, Color::Black, PieceType::King, 7);

    // Adjacent squares g1 (6), g2 (14), h2 (15) are attacked
    assert!(is_square_attacked(&board, 6, Color::White));
    assert!(is_square_attacked(&board, 14, Color::White));
    assert!(is_square_attacked(&board, 15, Color::White));

    // a2 (8) has linear diff 1 from h1 (7), must NOT wrap across board edge
    assert!(!is_square_attacked(&board, 8, Color::White));
    assert!(!is_square_attacked(&board, 0, Color::White));
}

#[test]
fn test_uci_parser_and_search_reject_illegal_moves() {
    // White bishop on e2 is pinned to White king on e1 by Black rook on e8
    let (board, color) = parse_full_fen("4r1k1/8/8/8/8/8/4B3/4K3 w - - 0 1").unwrap();

    // Moving the pinned bishop off the e-file is pseudo-legal but illegal
    assert!(Move::uci_user_parser("e2f3", &board, color).is_none());

    // Search when King is in check must return a legal check-evasion move
    let (check_board, c_color) = parse_full_fen("4r1k1/8/8/8/8/8/8/4K2R w K - 0 1").unwrap();
    let (best_mv, _) = search::search_best_move(&check_board, 2, c_color).unwrap();
    let mut after = check_board.clone();
    apply_move(&mut after, &best_mv, c_color);
    assert!(!rust_chess::engine::make_move::is_check(&after, c_color));
}

#[test]
fn test_promotions_all_four_pieces_and_uci_roundtrip() {
    let (board, color) = parse_full_fen("7k/P7/8/8/8/8/8/4K3 w - - 0 1").unwrap();
    let legal = generate_legal_moves(&board, color);
    let promo_moves: Vec<_> = legal.iter().filter(|m| m.from == 48 && m.to == 56).collect();
    assert_eq!(promo_moves.len(), 4);

    // Underpromotion via UCI parser + apply_move + move_to_uci
    let knight_promo = Move::uci_user_parser("a7a8n", &board, color).expect("a7a8n should be legal");
    assert_eq!(knight_promo.promotion, Some(PieceType::Knight));
    assert_eq!(Move::move_to_uci(&knight_promo), "a7a8n");

    // 4-char move without promotion suffix must not match promotion
    assert!(Move::uci_user_parser("a7a8", &board, color).is_none());

    let mut next = board.clone();
    apply_move(&mut next, &knight_promo, color);
    assert_ne!(next.boards[Color::White as usize][PieceType::Knight as usize] & (1u64 << 56), 0);
    assert_eq!(next.boards[Color::White as usize][PieceType::Queen as usize] & (1u64 << 56), 0);
}

#[test]
fn test_castling_requires_friendly_rook_on_corner() {
    // FEN claims KQkq castling rights, but h1 is empty and a1 has a White Bishop instead of a Rook
    let (board, color) = parse_full_fen("4k3/8/8/8/8/8/8/B3K3 w KQ - 0 1").unwrap();
    let legal = generate_legal_moves(&board, color);
    assert!(legal.iter().all(|m| !m.is_castling));
}

#[test]
fn test_evaluation_piece_values_orientation_and_symmetry() {
    // 1. Bishop (330) > Knight (320), Rook (500) > Bishop (330)
    let (bishop_pos, _) = parse_full_fen("4k3/8/8/8/3B4/8/8/4K3 w - - 0 1").unwrap();
    let (knight_pos, _) = parse_full_fen("4k3/8/8/8/3N4/8/8/4K3 w - - 0 1").unwrap();
    let (rook_pos, _) = parse_full_fen("4k3/8/8/8/3R4/8/8/4K3 w - - 0 1").unwrap();
    assert!(evaluation(&rook_pos, Color::White) > evaluation(&bishop_pos, Color::White));
    assert!(evaluation(&bishop_pos, Color::White) > evaluation(&knight_pos, Color::White));

    // 2. PST orientation: White pawn on 7th rank (e7) scores higher than unmoved pawn on 2nd rank (e2)
    let (pawn_e2, _) = parse_full_fen("k7/8/8/8/8/8/4P3/K7 w - - 0 1").unwrap();
    let (pawn_e7, _) = parse_full_fen("k7/4P3/8/8/8/8/8/K7 w - - 0 1").unwrap();
    assert!(evaluation(&pawn_e7, Color::White) > evaluation(&pawn_e2, Color::White));

    // 3. Exact vertical + color evaluation symmetry across asymmetric middlegame & endgame positions
    for fen in [
        "r1bq1rk1/pp2ppbp/2np1np1/8/2PNP3/2N1BP2/PP2B1PP/R2Q1RK1 w - - 4 9",
        "r3k2r/pppq1ppp/2npbn2/2b1p3/2B1P3/2NPBN2/PPPQ1PPP/R3K2R w KQkq - 4 8",
        "8/2k2p2/4p3/1P5p/P6P/4K1P1/8/8 w - - 0 35",
    ] {
        let (pos, _) = parse_full_fen(fen).unwrap();
        let mirrored = mirror_position(&pos);

        let w_eval = evaluation(&pos, Color::White);
        let b_mirrored_eval = evaluation(&mirrored, Color::Black);
        assert_eq!(w_eval, b_mirrored_eval, "Symmetry mismatch for FEN: {}", fen);
        assert_eq!(evaluation(&pos, Color::White), -evaluation(&pos, Color::Black));
    }
}

#[test]
fn test_search_horizon_mate_and_faster_mate_preference() {
    // Mate in 1 at depth 1 (leaf is at depth 0!)
    let (m1_board, color) = parse_full_fen("6k1/5ppp/8/8/8/8/5PPP/4R1K1 w - - 0 1").unwrap();
    let (mv_d1, score_d1) = search::search_best_move(&m1_board, 1, color).unwrap();
    assert_eq!(Move::move_to_uci(&mv_d1), "e1e8");
    assert_eq!(score_d1, MATE_SCORE - 1);

    // Position with both Mate-in-1 (Re8#) and slower winning/mating continuations at depth 3:
    // Engine must prefer immediate Mate-in-1 (score = MATE_SCORE - 1) over slower mates!
    let (mv_d3, score_d3) = search::search_best_move(&m1_board, 3, color).unwrap();
    assert_eq!(Move::move_to_uci(&mv_d3), "e1e8");
    assert_eq!(score_d3, MATE_SCORE - 1);
}

#[test]
fn test_fen_roundtrip_and_update_fen_special_moves() {
    let fen = "r3k2r/p1ppqpb1/bn2pnp1/3PN3/1p2P3/2N2Q1p/PPPBBPPP/R3K2R w KQkq - 3 12";
    let (board, color) = parse_full_fen(fen).unwrap();
    assert_eq!(board.halfmove_clock, 3);
    assert_eq!(board.fullmove_number, 12);
    assert_eq!(board_to_fen(&board, color), fen);

    // Castling in update_fen (both 6-field and 1-field)
    let after_castle = update_fen("e1", "g1", "r3k2r/8/8/8/8/8/8/R3K2R w KQkq - 0 1");
    assert_eq!(after_castle, "r3k2r/8/8/8/8/8/8/R4RK1 b kq - 1 1");
    assert_eq!(
        update_fen("e1", "g1", "r3k2r/8/8/8/8/8/8/R3K2R"),
        "r3k2r/8/8/8/8/8/8/R4RK1"
    );

    // En passant in update_fen
    let after_ep = update_fen("e5", "d6", "4k3/8/8/3pP3/8/8/8/4K3 w - d6 0 2");
    assert_eq!(after_ep, "4k3/8/3P4/8/8/8/8/4K3 b - - 0 2");

    // Underpromotion in update_fen
    let after_promo = update_fen("a7", "a8n", "7k/P7/8/8/8/8/8/4K3 w - - 0 1");
    assert_eq!(after_promo, "N6k/8/8/8/8/8/8/4K3 b - - 0 1");
}

#[test]
fn test_opening_book_keys_legality_and_zero_weight_safety() {
    let mut book: HashMap<String, HashMap<String, MoveEntry>> = HashMap::new();

    // Zero-count entry must return None without panicking on 0..0
    let start_fen = "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 0 1";
    let mut zero_moves = HashMap::new();
    zero_moves.insert(
        "e2e4".to_string(),
        MoveEntry {
            count: 0,
            piece: "P".to_string(),
        },
    );
    book.insert(book::book_key(start_fen), zero_moves);
    assert!(book::get_uci_move(&book, start_fen).is_none());

    // Side-to-move isolation & capture detection
    let white_fen = "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR w KQkq d6 0 2";
    let black_same_placement = "rnbqkbnr/ppp1pppp/8/3p4/4P3/8/PPPP1PPP/RNBQKBNR b KQkq - 0 2";

    let mut white_book_moves = HashMap::new();
    white_book_moves.insert(
        "e4d5".to_string(),
        MoveEntry {
            count: 10,
            piece: "P".to_string(),
        },
    );
    // Also insert an illegal move to verify book::opening filters it out
    white_book_moves.insert(
        "e1e2".to_string(),
        MoveEntry {
            count: 0,
            piece: "K".to_string(),
        },
    );
    book.insert(book::book_key(white_fen), white_book_moves);

    // Same piece placement with Black to move must NOT match White's book key
    assert!(book::get_uci_move(&book, black_same_placement).is_none());

    // Legal book capture sets is_capture = true
    let (board, color) = parse_full_fen(white_fen).unwrap();
    let mv = book::opening(&book, white_fen, &board, color).expect("e4d5 book move should return");
    assert_eq!(Move::move_to_uci(&mv), "e4d5");
    assert!(mv.is_capture);

    // JSON schema deserialization & 4-field FEN lookup check (startpos and after 1. e2e4)
    let sample_json = r#"{
        "rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq -": {
            "e2e4": { "count": 100, "piece": "P" }
        },
        "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3": {
            "c7c5": { "count": 80, "piece": "P" }
        }
    }"#;
    let parsed_book: HashMap<String, HashMap<String, MoveEntry>> =
        serde_json::from_str(sample_json).unwrap();
    let (start_board, start_color) = parse_full_fen(start_fen).unwrap();
    let start_book_mv = book::opening(&parsed_book, start_fen, &start_board, start_color)
        .expect("startpos should resolve from JSON book");
    assert!(generate_legal_moves(&start_board, start_color).contains(&start_book_mv));

    let after_e4_fen = "rnbqkbnr/pppppppp/8/8/4P3/8/PPPP1PPP/RNBQKBNR b KQkq e3 0 1";
    let (e4_board, e4_color) = parse_full_fen(after_e4_fen).unwrap();
    let e4_book_mv = book::opening(&parsed_book, after_e4_fen, &e4_board, e4_color)
        .expect("1. e4 position with ep square e3 should resolve from JSON book");
    assert!(generate_legal_moves(&e4_board, e4_color).contains(&e4_book_mv));

    // Optional integration check when local book.json has been generated via scripts/make_book.py
    if let Ok(raw) = std::fs::read_to_string("src/opening_book/book.json") {
        let real_book: HashMap<String, HashMap<String, MoveEntry>> =
            serde_json::from_str(&raw).unwrap();
        let local_start_mv = book::opening(&real_book, start_fen, &start_board, start_color)
            .expect("startpos should exist in generated book.json");
        assert!(generate_legal_moves(&start_board, start_color).contains(&local_start_mv));

        let local_e4_mv = book::opening(&real_book, after_e4_fen, &e4_board, e4_color)
            .expect("1. e4 position with ep square e3 should exist in generated book.json");
        assert!(generate_legal_moves(&e4_board, e4_color).contains(&local_e4_mv));
    }
}

#[test]
fn test_game_outcomes_stalemate_and_draws() {
    // Stalemate: Black king on h8, White queen on g6, White king on f7, Black to move
    let (stale_board, stale_color) = parse_full_fen("7k/5K2/6Q1/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        game_over::check_game_outcome(&stale_board, stale_color, 1),
        GameOutcome::Stalemate
    );

    // Checkmate: Black king on h8, White queen on g7, White king on f7, Black to move
    let (mate_board, mate_color) = parse_full_fen("7k/5KQ1/8/8/8/8/8/8 b - - 0 1").unwrap();
    assert_eq!(
        game_over::check_game_outcome(&mate_board, mate_color, 1),
        GameOutcome::Checkmate {
            winner: Color::White
        }
    );

    // Insufficient material: K+B vs K
    let (insuff_board, insuff_color) = parse_full_fen("7k/8/8/8/3B4/8/8/4K3 w - - 0 1").unwrap();
    assert_eq!(
        game_over::check_game_outcome(&insuff_board, insuff_color, 1),
        GameOutcome::DrawInsufficientMaterial
    );

    // 50-move rule (halfmove_clock >= 100)
    let (fifty_board, fifty_color) =
        parse_full_fen("4k3/8/8/8/8/8/4R3/4K3 w - - 100 75").unwrap();
    assert_eq!(
        game_over::check_game_outcome(&fifty_board, fifty_color, 1),
        GameOutcome::DrawFiftyMoveRule
    );

    // Threefold repetition
    let (rep_board, rep_color) =
        parse_full_fen("rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR w KQkq - 4 3").unwrap();
    assert_eq!(
        game_over::check_game_outcome(&rep_board, rep_color, 3),
        GameOutcome::DrawThreefoldRepetition
    );
}
