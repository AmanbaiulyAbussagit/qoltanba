//! Soundness checks on the circuit itself: a wrong secret or a wrong public input must fail.
use ff::Field;
use group::{Curve, GroupEncoding};
use halo2_proofs::{circuit::Value, dev::MockProver};
use orchard::keys::{FullViewingKey, Scope, SpendAuthorizingKey, SpendingKey};
use orchard::primitives::redpallas::{SpendAuth, VerificationKey};
use pasta_curves::pallas;
use qoltanba::circuit::{public_inputs, AddressCircuit, K};

fn point(bytes: &[u8]) -> pallas::Point {
    Option::from(pallas::Point::from_bytes(bytes.try_into().unwrap())).unwrap()
}

fn honest(key: u8) -> (AddressCircuit, Vec<pallas::Base>) {
    use pasta_curves::arithmetic::CurveExt;
    let sk = SpendingKey::from_bytes([key; 32]).unwrap();
    let fvk = FullViewingKey::from(&sk);
    let raw = fvk.address_at(0u32, Scope::External).to_raw_address_bytes();
    let g_d = pallas::Point::hash_to_curve("z.cash:Orchard-gd")(&raw[..11]);
    let alpha = pallas::Scalar::random(&mut rand::rng());
    let rk: [u8; 32] = (&VerificationKey::<SpendAuth>::from(&SpendAuthorizingKey::from(&sk).randomize(&alpha))).into();
    let circuit = AddressCircuit {
        ak: Value::known(point(&fvk.to_bytes()[..32]).to_affine()),
        nk: Value::known(fvk.nk().inner()),
        rivk: Value::known(fvk.rivk(Scope::External).inner()),
        alpha: Value::known(alpha),
        g_d: Value::known(g_d.to_affine()),
    };
    (circuit, public_inputs(&point(&rk), &g_d, &point(&raw[11..])).unwrap())
}

fn accepts(circuit: &AddressCircuit, inputs: &[pallas::Base]) -> bool {
    MockProver::run(K, circuit, vec![inputs.to_vec()]).unwrap().verify().is_ok()
}

#[test]
fn honest_witness_is_accepted_and_each_public_input_is_bound() {
    let (circuit, inputs) = honest(7);
    assert!(accepts(&circuit, &inputs));
    for i in 0..inputs.len() {
        let mut wrong = inputs.clone();
        wrong[i] += pallas::Base::one();
        assert!(!accepts(&circuit, &wrong), "public input {i} is not bound");
    }
}

#[test]
fn each_secret_is_bound() {
    let (circuit, inputs) = honest(7);
    let (other, other_inputs) = honest(9);
    let swaps: [(&str, AddressCircuit); 5] = [
        ("ak", AddressCircuit { ak: other.ak, ..circuit.clone() }),
        ("nk", AddressCircuit { nk: other.nk, ..circuit.clone() }),
        ("rivk", AddressCircuit { rivk: other.rivk, ..circuit.clone() }),
        ("alpha", AddressCircuit { alpha: other.alpha, ..circuit.clone() }),
        ("g_d", AddressCircuit { g_d: other.g_d, ..circuit.clone() }),
    ];
    for (name, wrong) in swaps {
        assert!(!accepts(&wrong, &inputs), "{name} is not bound");
    }
    assert!(!accepts(&other, &inputs));
    assert!(accepts(&other, &other_inputs));
}
