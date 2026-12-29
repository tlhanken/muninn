//! Runs all-MiniLM-L6-v2.

use std::fs;
use std::path::Path;

use muninn_disk::{Error, Result, file};
use sha2::{Digest, Sha256};
use tract_onnx::prelude::*;

use crate::Meaning;
use crate::tokens::Tokens;

/// How many pieces the model reads at once, with start and end.
const LONGEST: usize = 256;
/// Found with the practice questions in `muninn-eval/golden-practice`.
const ENOUGH: f32 = 0.25;

/// The model all-MiniLM-L6-v2, from a folder with `model.onnx` and
/// `vocab.txt`.
#[derive(Debug)]
pub struct MiniLm {
    name: String,
    tokens: Tokens,
    plan: Arc<TypedRunnableModel>,
}

impl MiniLm {
    /// Loads the model.
    pub fn open(folder: &Path) -> Result<Self> {
        let path = folder.join("model.onnx");
        let bytes = fs::read(&path).map_err(Error::io(&path))?;
        let digest = Sha256::digest(&bytes);
        let name = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
        let tokens = Tokens::new(&file::read(&folder.join("vocab.txt"))?);
        let tokens = tokens.ok_or_else(|| unusable("vocab.txt lacks a special piece"))?;
        Ok(Self {
            name,
            tokens,
            plan: load(&bytes).map_err(|error| unusable(&error.to_string()))?,
        })
    }

    fn run(&self, pieces: &[i64]) -> TractResult<Vec<f32>> {
        let middle = pieces.iter().copied();
        let ids: Vec<_> = [self.tokens.start]
            .into_iter()
            .chain(middle)
            .chain([self.tokens.end])
            .collect();
        let row = |values: Vec<i64>| Tensor::from_shape(&[1, values.len()], &values);
        let (mask, kinds) = (vec![1; ids.len()], vec![0; ids.len()]);
        let input = tvec!(row(ids)?.into(), row(mask)?.into(), row(kinds)?.into());
        let output = self.plan.run(input)?;
        let words = output[0].to_plain_array_view::<f32>()?;
        // One vector for each piece becomes their average, of length one.
        let width = words.shape()[2];
        let mut sum = vec![0.0_f32; width];
        for (at, value) in words.iter().enumerate() {
            sum[at % width] += value;
        }
        let length = sum.iter().map(|v| v * v).sum::<f32>().sqrt();
        Ok(sum
            .into_iter()
            .map(|v| v / length.max(f32::MIN_POSITIVE))
            .collect())
    }
}

impl Meaning for MiniLm {
    fn name(&self) -> &str {
        &self.name
    }

    fn enough(&self) -> f32 {
        ENOUGH
    }

    fn vectors(&self, text: &str) -> Result<Vec<Vec<f32>>> {
        let pieces = self.tokens.split(text);
        let parts = pieces.chunks(LONGEST - 2).map(|part| self.run(part));
        let vectors: TractResult<_> = parts.collect();
        vectors.map_err(|error| unusable(&error.to_string()))
    }
}

fn load(bytes: &[u8]) -> TractResult<Arc<TypedRunnableModel>> {
    let mut model = tract_onnx::onnx().model_for_read(&mut &*bytes)?;
    let length = model.symbols.sym("length");
    for input in 0..3 {
        let shape = tvec!(1.to_dim(), length.to_dim());
        model.set_input_fact(input, InferenceFact::dt_shape(i64::datum_type(), shape))?;
    }
    model.into_optimized()?.into_runnable()
}

fn unusable(reason: &str) -> Error {
    Error::Refused("MeaningModel", reason.to_owned())
}
