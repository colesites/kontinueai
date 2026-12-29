// Reading a reply as it is written: server-sent events in OpenAI's format.

use serde_json::Value;

#[derive(Debug, PartialEq)]
pub enum Piece {
    Text(String),
    Reasoning(String),
    Error(String),
    /// The model ended the reply; true when it ran out of room.
    End { cut_off: bool },
}

/// Bytes arrive cut anywhere, even inside a letter, so whole lines are read.
#[derive(Default)]
pub struct Reader {
    waiting: Vec<u8>,
}

impl Reader {
    pub fn read(&mut self, bytes: &[u8]) -> Vec<Piece> {
        self.waiting.extend_from_slice(bytes);
        let Some(end) = self.waiting.iter().rposition(|byte| *byte == b'\n') else { return Vec::new() };
        let whole: Vec<u8> = self.waiting.drain(..=end).collect();
        String::from_utf8_lossy(&whole).lines().flat_map(line).collect()
    }
}

fn line(line: &str) -> Vec<Piece> {
    let Some(data) = line.strip_prefix("data:").map(str::trim) else { return Vec::new() };
    if data == "[DONE]" {
        return vec![Piece::End { cut_off: false }];
    }
    let Ok(event) = serde_json::from_str::<Value>(data) else { return Vec::new() };
    if let Some(error) = event.get("error").filter(|error| !error.is_null()) {
        let said = error["message"].as_str().or(error.as_str()).unwrap_or("The model stopped with an error.");
        return vec![Piece::Error(said.to_string())];
    }
    let choice = &event["choices"][0];
    let text = |key: &str| choice["delta"][key].as_str().filter(|text| !text.is_empty()).map(str::to_string);
    let mut pieces = Vec::new();
    pieces.extend(text("reasoning").or_else(|| text("reasoning_content")).map(Piece::Reasoning));
    pieces.extend(text("content").map(Piece::Text));
    pieces.extend(choice["finish_reason"].as_str().map(|reason| Piece::End { cut_off: reason == "length" }));
    pieces
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reply_reads_the_same_however_it_is_cut() {
        let sent = "data: {\"choices\":[{\"delta\":{\"reasoning\":\"hm\"}}]}\r\n\r\n: ping\n\ndata: {\"choices\":[{\"delta\":{\"content\":\"héé 👋\"}}]}\n\ndata: {\"choices\":[{\"delta\":{},\"finish_reason\":\"length\"}]}\n\ndata: [DONE]\n\n".as_bytes();
        let expected = [Piece::Reasoning("hm".into()), Piece::Text("héé 👋".into()), Piece::End { cut_off: true }, Piece::End { cut_off: false }];
        for size in [1, 2, 7, 64, sent.len()] {
            let mut reader = Reader::default();
            let pieces: Vec<Piece> = sent.chunks(size).flat_map(|chunk| reader.read(chunk)).collect();
            assert_eq!(pieces, expected, "in pieces of {size}");
        }
    }

    #[test]
    fn an_error_in_the_middle_is_told() {
        let pieces = Reader::default().read(b"data: {\"error\":{\"message\":\"Overloaded\"}}\n");
        assert_eq!(pieces, [Piece::Error("Overloaded".into())]);
    }
}
