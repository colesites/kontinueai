// The models Kontinue offers. The list comes from the server; none are named here.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Model {
    pub id: String,
    pub name: String,
    pub provider: String,
    #[serde(default)]
    pub description: String,
    /// Your plan has it. The server checks again when you send.
    #[serde(default)]
    pub included: bool,
    #[serde(default)]
    pub reasoning: bool,
    #[serde(default)]
    pub vision: bool,
    #[serde(default)]
    pub tools: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalogue {
    pub plan: String,
    pub default_model: String,
    pub models: Vec<Model>,
    /// For Kontinue's own agent in Workspaces.
    #[serde(default)]
    pub coding: Vec<CodeModel>,
    #[serde(default)]
    pub canvas: Vec<CanvasModel>,
}

/// Makes images or videos in Canvas.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CanvasModel {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub description: String,
    /// "image" or "video".
    pub kind: String,
    pub ratios: Vec<String>,
    /// Seconds a video can be.
    pub durations: Vec<u32>,
}

static CANVAS: std::sync::Mutex<Vec<CanvasModel>> = std::sync::Mutex::new(Vec::new());

pub fn keep_canvas(models: &[CanvasModel]) { if !models.is_empty() { *CANVAS.lock().unwrap() = models.to_vec(); } }

/// What Canvas offers: the server's list, or Kontinue's own two until it is there.
pub fn canvas() -> Vec<CanvasModel> {
    let known = CANVAS.lock().unwrap().clone();
    if !known.is_empty() { return known }
    let own = |id: &str, name: &str, kind: &str, durations: &[u32]| CanvasModel { id: id.into(), name: name.into(), provider: "Kontinue".into(), description: String::new(), kind: kind.into(), ratios: ["16:9", "9:16", "1:1", "4:3", "3:4", "21:9"].map(String::from).to_vec(), durations: durations.to_vec() };
    vec![own("kontinue/k-image-1.0", "K-Image 1.0", "image", &[]), own("kontinue/k-video-1.0", "K-Video 1.0", "video", &[5, 10, 15, 30, 60])]
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct CodeModel {
    pub id: String,
    pub name: String,
    pub provider: String,
    pub description: String,
    pub included: bool,
    /// The lowest plan that has it.
    pub needs: String,
    pub efforts: Vec<String>,
    pub can_disable: bool,
    pub context_window: f64,
    pub fast: bool,
    pub is_default: bool,
    pub tier: String,
    /// What a request uses, next to the default model.
    pub uses: Option<f64>,
}

impl Catalogue {
    pub fn get(&self, id: &str) -> Option<&Model> {
        self.models.iter().find(|model| model.id == id)
    }

    /// Yours if the plan still has it, else the default.
    pub fn choose(&self, wanted: Option<&str>) -> Option<&Model> {
        let usable = |id: &str| self.get(id).filter(|model| model.included);
        wanted.and_then(usable).or_else(|| usable(&self.default_model)).or_else(|| self.models.iter().find(|model| model.included))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_model_outside_the_plan_is_never_chosen() {
        let list: Catalogue = serde_json::from_value(serde_json::json!({ "plan": "free", "defaultModel": "a", "models": [
            { "id": "a", "name": "Base One", "provider": "kontinue", "included": true },
            { "id": "b", "name": "Big", "provider": "openai", "included": false },
        ] }))
        .unwrap();
        assert_eq!(list.choose(Some("b")).unwrap().id, "a");
        assert_eq!(list.choose(None).unwrap().id, "a");
        assert!(Catalogue::default().choose(Some("a")).is_none());
    }
}
