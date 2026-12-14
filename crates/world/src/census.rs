// Released under the MIT License.
// Copyright, 2026, by Samuel Williams.

//! The census of an environment's materials: for each tier, the shader variants they need and the texture reads a pixel
//! of each costs, against the tier's budget, and the layers each drops past it. Each environment's tests take it of
//! every material it declares, on CI, and fail if any tier is over its budget. See `docs/proposals/material-model.md`,
//! section 4.
use std::fmt;

use crate::material::{Material, Variant};
use crate::{Tier, TierBudget};

/// What one tier draws of an environment's materials.
#[derive(Clone, Debug, PartialEq)]
pub struct TierCensus {
    pub tier: Tier,
    pub budget: TierBudget,
    /// Each variant needed, with how many materials need it, in the order first met.
    pub variants: Vec<(Variant, usize)>,
    /// Each material's reads a pixel at most, in the order counted.
    pub reads: Vec<usize>,
    /// How many layers each material drops, past the budget, in the order counted.
    pub dropped: Vec<usize>,
}

impl TierCensus {
    /// The most reads a pixel of any of its materials costs.
    pub fn most_reads(&self) -> usize {
        self.reads.iter().copied().max().unwrap_or(0)
    }
}

/// What is over a tier's budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overrun {
    /// More variants than the tier affords an environment.
    Variants {
        tier: Tier,
        variants: usize,
        budget: usize,
    },
    /// The material of that index, in the order counted, costing a pixel more reads than the tier affords.
    Reads {
        tier: Tier,
        material: usize,
        reads: usize,
        budget: usize,
    },
}

impl fmt::Display for Overrun {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Overrun::Variants {
                tier,
                variants,
                budget,
            } => write!(
                formatter,
                "{tier} needs {variants} variants, past its budget of {budget}"
            ),
            Overrun::Reads {
                tier,
                material,
                reads,
                budget,
            } => write!(
                formatter,
                "{tier} reads material {material} {reads} times a pixel, past its budget of {budget}"
            ),
        }
    }
}

/// What each tier draws of an environment's materials, from the least tier to the most.
#[derive(Clone, Debug, PartialEq)]
pub struct Census {
    pub tiers: Vec<TierCensus>,
}

impl Census {
    /// The census of `materials`, each as [`Material::features`] reduces it in each tier.
    pub fn of<'a>(materials: impl IntoIterator<Item = &'a Material> + Clone) -> Self {
        let tiers = Tier::ALL
            .into_iter()
            .map(|tier| {
                let mut census = TierCensus {
                    tier,
                    budget: tier.budget(),
                    variants: Vec::new(),
                    reads: Vec::new(),
                    dropped: Vec::new(),
                };
                for material in materials.clone() {
                    let features = material.features(tier);
                    match census
                        .variants
                        .iter_mut()
                        .find(|(variant, _)| *variant == features.variant)
                    {
                        Some((_, count)) => *count += 1,
                        None => census.variants.push((features.variant, 1)),
                    }
                    census.reads.push(features.reads);
                    census.dropped.push(features.dropped);
                }
                census
            })
            .collect();
        Self { tiers }
    }

    /// What is over each tier's budget: none if every tier is within it.
    pub fn overruns(&self) -> Vec<Overrun> {
        let mut overruns = Vec::new();
        for census in &self.tiers {
            let budget = census.budget;
            if census.variants.len() > budget.variants {
                overruns.push(Overrun::Variants {
                    tier: census.tier,
                    variants: census.variants.len(),
                    budget: budget.variants,
                });
            }
            for (material, reads) in census.reads.iter().copied().enumerate() {
                if reads > budget.reads {
                    overruns.push(Overrun::Reads {
                        tier: census.tier,
                        material,
                        reads,
                        budget: budget.reads,
                    });
                }
            }
        }
        overruns
    }
}

/// Each tier: its variants and the most reads a pixel against its budget, each variant with how many materials need
/// it, and each material that drops layers.
impl fmt::Display for Census {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut text = String::new();
        for census in &self.tiers {
            text.push_str(&format!(
                "{}: {} variants, of {}; at most {} reads a pixel, of {}\n",
                census.tier,
                census.variants.len(),
                census.budget.variants,
                census.most_reads(),
                census.budget.reads
            ));
            for (variant, count) in &census.variants {
                text.push_str(&format!("  {count} × {variant}\n"));
            }
            for (material, dropped) in census.dropped.iter().enumerate() {
                if *dropped > 0 {
                    text.push_str(&format!(
                        "  material {material} drops {dropped} past {} layers\n",
                        census.budget.layers
                    ));
                }
            }
        }
        formatter.write_str(&text)
    }
}

#[cfg(test)]
mod tests;
