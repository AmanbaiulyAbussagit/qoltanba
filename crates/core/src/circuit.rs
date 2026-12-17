//! The address-signature circuit.
//!
//! It is the part of the Orchard Action circuit that links a spend key to an address, and nothing else:
//! there is no note, no nullifier, no Merkle path and no value.
//!
//! Public inputs: `rk`, `g_d`, `pk_d` (two coordinates each).
//! Statement: the prover knows `ak`, `nk`, `rivk`, `alpha` such that
//!   rk   = ak + [alpha] SpendAuthG
//!   ivk  = Commit^ivk_rivk(Extract(ak), nk)
//!   pk_d = [ivk] g_d
//!
//! Every gadget comes unchanged from the official `orchard` and `halo2_gadgets` crates.
//! `CircuitVersion::AnchoredBase` selects the variable-base multiplication that was fixed in May 2026;
//! the older one is unsound and must never be used here.
use group::Curve;
use halo2_gadgets::{
    ecc::{
        chip::{EccChip, EccConfig},
        CircuitVersion, FixedPoint, NonIdentityPoint, ScalarFixed, ScalarVar,
    },
    sinsemilla::chip::{SinsemillaChip, SinsemillaConfig},
    utilities::lookup_range_check::{LookupRangeCheck, LookupRangeCheckConfig},
};
use halo2_proofs::{
    circuit::{floor_planner, Layouter, Value},
    plonk::{Advice, Circuit, Column, ConstraintSystem, Error, Instance},
};
use orchard::{
    circuit::{
        commit_ivk::{CommitIvkChip, CommitIvkConfig},
        gadget::{assign_free_advice, commit_ivk},
    },
    constants::{OrchardCommitDomains, OrchardFixedBases, OrchardFixedBasesFull, OrchardHashDomains},
};
use pasta_curves::{arithmetic::CurveAffine, pallas};

/// The circuit has 2^11 rows, the same as the Orchard Action circuit.
pub const K: u32 = 11;

#[derive(Clone, Debug)]
pub struct Config {
    primary: Column<Instance>,
    advices: [Column<Advice>; 10],
    ecc: EccConfig<OrchardFixedBases>,
    sinsemilla: SinsemillaConfig<OrchardHashDomains, OrchardCommitDomains, OrchardFixedBases>,
    commit_ivk: CommitIvkConfig,
}

/// The secret side of the statement. `Default` gives the empty circuit used for key generation.
#[derive(Clone, Default)]
pub struct AddressCircuit {
    pub ak: Value<pallas::Affine>,
    pub nk: Value<pallas::Base>,
    pub rivk: Value<pallas::Scalar>,
    pub alpha: Value<pallas::Scalar>,
    pub g_d: Value<pallas::Affine>,
}

impl Circuit<pallas::Base> for AddressCircuit {
    type Config = Config;
    type FloorPlanner = floor_planner::V1;

    fn without_witnesses(&self) -> Self {
        Self::default()
    }

    fn configure(meta: &mut ConstraintSystem<pallas::Base>) -> Config {
        let advices: [Column<Advice>; 10] = std::array::from_fn(|_| meta.advice_column());
        let table_idx = meta.lookup_table_column();
        let lookup = (table_idx, meta.lookup_table_column(), meta.lookup_table_column());
        let primary = meta.instance_column();
        meta.enable_equality(primary);
        for advice in advices.iter() {
            meta.enable_equality(*advice);
        }
        let lagrange = std::array::from_fn(|_| meta.fixed_column());
        meta.enable_constant(lagrange[0]);
        let range_check = LookupRangeCheckConfig::configure(meta, advices[9], table_idx);
        let ecc = EccChip::<OrchardFixedBases>::configure(meta, advices, lagrange, range_check);
        let sinsemilla = SinsemillaChip::configure(
            meta,
            advices[..5].try_into().expect("five columns"),
            advices[6],
            lagrange[0],
            lookup,
            range_check,
            false,
        );
        let commit_ivk = CommitIvkChip::configure(meta, advices);
        Config { primary, advices, ecc, sinsemilla, commit_ivk }
    }

    fn synthesize(&self, config: Config, mut layouter: impl Layouter<pallas::Base>) -> Result<(), Error> {
        SinsemillaChip::load(config.sinsemilla.clone(), &mut layouter)?;
        let ecc = EccChip::construct(config.ecc.clone(), CircuitVersion::AnchoredBase);

        let ak = NonIdentityPoint::new(ecc.clone(), layouter.namespace(|| "ak"), self.ak)?;
        let g_d = NonIdentityPoint::new(ecc.clone(), layouter.namespace(|| "g_d"), self.g_d)?;
        let nk = assign_free_advice(layouter.namespace(|| "nk"), config.advices[0], self.nk)?;

        // rk = ak + [alpha] SpendAuthG
        let alpha = ScalarFixed::new(ecc.clone(), layouter.namespace(|| "alpha"), self.alpha)?;
        let (shift, _) = FixedPoint::from_inner(ecc.clone(), OrchardFixedBasesFull::SpendAuthG)
            .mul(layouter.namespace(|| "[alpha] SpendAuthG"), alpha)?;
        let rk = shift.add(layouter.namespace(|| "rk"), &ak)?;

        // ivk = Commit^ivk_rivk(Extract(ak), nk)
        let rivk = ScalarFixed::new(ecc.clone(), layouter.namespace(|| "rivk"), self.rivk)?;
        let ivk = commit_ivk(
            SinsemillaChip::construct(config.sinsemilla.clone()),
            ecc.clone(),
            CommitIvkChip::construct(config.commit_ivk.clone()),
            layouter.namespace(|| "CommitIvk"),
            ak.extract_p().inner().clone(),
            nk,
            rivk,
        )?;

        // pk_d = [ivk] g_d
        let ivk = ScalarVar::from_base(ecc.clone(), layouter.namespace(|| "ivk"), ivk.inner())?;
        let (pk_d, _) = g_d.mul(layouter.namespace(|| "[ivk] g_d"), ivk)?;

        let outputs = [
            rk.inner().x().cell(),
            rk.inner().y().cell(),
            g_d.inner().x().cell(),
            g_d.inner().y().cell(),
            pk_d.inner().x().cell(),
            pk_d.inner().y().cell(),
        ];
        for (row, cell) in outputs.into_iter().enumerate() {
            layouter.constrain_instance(cell, config.primary, row)?;
        }
        Ok(())
    }
}

/// The six public inputs. `None` if one of the points is the identity.
pub fn public_inputs(rk: &pallas::Point, g_d: &pallas::Point, pk_d: &pallas::Point) -> Option<Vec<pallas::Base>> {
    let mut out = Vec::with_capacity(6);
    for point in [rk, g_d, pk_d] {
        let coordinates = Option::<pasta_curves::arithmetic::Coordinates<_>>::from(point.to_affine().coordinates())?;
        out.push(*coordinates.x());
        out.push(*coordinates.y());
    }
    Some(out)
}
