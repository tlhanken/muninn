use super::{Tokens, words};

const LIST: &str =
    "[CLS]\n[SEP]\n[UNK]\ncafe\nsao\n-\npaulo\n3\n.\n5\n##€\nsuper\n##cal\n北\n京\nit\n'\ns";

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-006"))]
#[test]
fn text_is_split_as_the_model_was_trained() {
    let tokens = Tokens::new(LIST).expect("a word list");
    let known: Vec<_> = LIST.lines().collect();
    let split = |text: &str| -> Vec<_> {
        let pieces = tokens.split(text).into_iter();
        pieces
            .map(|id| known[usize::try_from(id).expect("an index")])
            .collect()
    };
    // These match what the model's own tokenizer makes of the same words.
    assert_eq!(split("Café São-Paulo"), ["cafe", "sao", "-", "paulo"]);
    assert_eq!(split("It's 3.5€"), ["it", "'", "s", "3", ".", "5", "##€"]);
    assert_eq!(split("supercal 北京"), ["super", "##cal", "北", "京"]);
    // One unknown part makes the whole word unknown.
    assert_eq!(split("superman"), ["[UNK]"]);
    assert_eq!(split(&"super".repeat(30)), ["[UNK]"]);
    assert_eq!(words(" \n\u{0}"), Vec::<String>::new());
}

#[test]
fn a_list_without_special_pieces_is_refused() {
    assert!(Tokens::new("a\nb").is_none());
}
