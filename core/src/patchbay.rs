//! El patch bay: qué fuente (programa o micrófono) suena en qué salida.

/// Máximo de salidas a la vez para una misma fuente.
pub const MAX_OUTPUTS_PER_SOURCE: usize = 3;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError {
    AlreadyLinked,
    TooManyOutputs,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PatchBay {
    /// (clave de fuente, id de salida), en el orden en que se conectaron.
    links: Vec<(String, String)>,
}

impl PatchBay {
    pub fn from_links(links: Vec<(String, String)>) -> Self {
        let mut pb = PatchBay::default();
        for (s, o) in links {
            let _ = pb.connect(&s, &o);
        }
        pb
    }

    pub fn links(&self) -> &[(String, String)] {
        &self.links
    }

    pub fn is_linked(&self, source: &str, output: &str) -> bool {
        self.links.iter().any(|(s, o)| s == source && o == output)
    }

    pub fn connect(&mut self, source: &str, output: &str) -> Result<(), LinkError> {
        if self.is_linked(source, output) {
            return Err(LinkError::AlreadyLinked);
        }
        if self.outputs_of(source).len() >= MAX_OUTPUTS_PER_SOURCE {
            return Err(LinkError::TooManyOutputs);
        }
        self.links.push((source.to_string(), output.to_string()));
        Ok(())
    }

    /// Devuelve `true` si había un cable y se ha quitado.
    pub fn disconnect(&mut self, source: &str, output: &str) -> bool {
        let before = self.links.len();
        self.links.retain(|(s, o)| !(s == source && o == output));
        before != self.links.len()
    }

    pub fn outputs_of(&self, source: &str) -> Vec<String> {
        self.links
            .iter()
            .filter(|(s, _)| s == source)
            .map(|(_, o)| o.clone())
            .collect()
    }

    pub fn has_any(&self, source: &str) -> bool {
        self.links.iter().any(|(s, _)| s == source)
    }

    /// Quita una salida y devuelve los cables que tenía (para poder deshacer).
    pub fn remove_output(&mut self, output: &str) -> Vec<(String, String)> {
        let (gone, keep): (Vec<_>, Vec<_>) = self.links.drain(..).partition(|(_, o)| o == output);
        self.links = keep;
        gone
    }
}
