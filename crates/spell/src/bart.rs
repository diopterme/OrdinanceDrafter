//! 다듬 교정기의 뼈대(KoBART, `config.json`): 인코더ㆍ디코더 6층, 768칸, 머리 16개, 낱말 30,000개.
//! Hugging Face `BartForConditionalGeneration`과 같은 셈(층 뒤 정규화, 위치 번호 +2, 출력은 낱말표와 공유).

use candle_core::{D, DType, Device, Module, Result, Tensor};
use candle_nn::{Embedding, LayerNorm, Linear, VarBuilder, embedding, layer_norm, linear};

const D_MODEL: usize = 768;
const HEADS: usize = 16;
const FFN: usize = 3072;
const LAYERS: usize = 6;
const VOCAB: usize = 30000;
const POSITIONS: usize = 1028;
/// BART 위치 번호는 2부터 센다.
const POS_OFFSET: u32 = 2;
const EPS: f64 = 1e-5;

struct Attention {
    q: Linear,
    k: Linear,
    v: Linear,
    out: Linear,
}

impl Attention {
    fn new(vb: VarBuilder) -> Result<Self> {
        Ok(Self {
            q: linear(D_MODEL, D_MODEL, vb.pp("q_proj"))?,
            k: linear(D_MODEL, D_MODEL, vb.pp("k_proj"))?,
            v: linear(D_MODEL, D_MODEL, vb.pp("v_proj"))?,
            out: linear(D_MODEL, D_MODEL, vb.pp("out_proj"))?,
        })
    }

    /// `x`가 묻고 `kv`를 본다. `causal`이면 뒤 자리를 보지 않는다(디코더 자기 주의).
    fn forward(&self, x: &Tensor, kv: &Tensor, causal: bool) -> Result<Tensor> {
        let (b, t, _) = x.dims3()?;
        let s = kv.dim(1)?;
        let hd = D_MODEL / HEADS;
        let split =
            |y: Tensor, n: usize| y.reshape((b, n, HEADS, hd))?.transpose(1, 2)?.contiguous();
        let q = split((self.q.forward(x)? * (hd as f64).powf(-0.5))?, t)?;
        let k = split(self.k.forward(kv)?, s)?;
        let v = split(self.v.forward(kv)?, s)?;
        let mut w = q.matmul(&k.t()?)?;
        if causal {
            let mask: Vec<f32> = (0..t)
                .flat_map(|i| (0..s).map(move |j| if j > i { f32::NEG_INFINITY } else { 0.0 }))
                .collect();
            w = w.broadcast_add(&Tensor::from_vec(mask, (t, s), x.device())?)?;
        }
        let w = candle_nn::ops::softmax_last_dim(&w)?;
        let o = w.matmul(&v)?.transpose(1, 2)?.reshape((b, t, D_MODEL))?;
        self.out.forward(&o)
    }
}

struct Ffn {
    fc1: Linear,
    fc2: Linear,
    norm: LayerNorm,
}

impl Ffn {
    fn new(vb: &VarBuilder) -> Result<Self> {
        Ok(Self {
            fc1: linear(D_MODEL, FFN, vb.pp("fc1"))?,
            fc2: linear(FFN, D_MODEL, vb.pp("fc2"))?,
            norm: layer_norm(D_MODEL, EPS, vb.pp("final_layer_norm"))?,
        })
    }

    fn forward(&self, h: &Tensor) -> Result<Tensor> {
        let y = self.fc2.forward(&self.fc1.forward(h)?.gelu_erf()?)?;
        self.norm.forward(&(h + y)?)
    }
}

struct EncoderLayer {
    attn: Attention,
    attn_norm: LayerNorm,
    ffn: Ffn,
}

struct DecoderLayer {
    attn: Attention,
    attn_norm: LayerNorm,
    cross: Attention,
    cross_norm: LayerNorm,
    ffn: Ffn,
}

pub struct Bart {
    shared: Embedding,
    enc_pos: Embedding,
    dec_pos: Embedding,
    enc_norm: LayerNorm,
    dec_norm: LayerNorm,
    enc: Vec<EncoderLayer>,
    dec: Vec<DecoderLayer>,
    bias: Tensor,
    device: Device,
}

impl Bart {
    pub fn load(vb: VarBuilder) -> Result<Self> {
        let m = vb.pp("model");
        let enc = (0..LAYERS)
            .map(|i| {
                let l = m.pp(format!("encoder.layers.{i}"));
                Ok(EncoderLayer {
                    attn: Attention::new(l.pp("self_attn"))?,
                    attn_norm: layer_norm(D_MODEL, EPS, l.pp("self_attn_layer_norm"))?,
                    ffn: Ffn::new(&l)?,
                })
            })
            .collect::<Result<_>>()?;
        let dec = (0..LAYERS)
            .map(|i| {
                let l = m.pp(format!("decoder.layers.{i}"));
                Ok(DecoderLayer {
                    attn: Attention::new(l.pp("self_attn"))?,
                    attn_norm: layer_norm(D_MODEL, EPS, l.pp("self_attn_layer_norm"))?,
                    cross: Attention::new(l.pp("encoder_attn"))?,
                    cross_norm: layer_norm(D_MODEL, EPS, l.pp("encoder_attn_layer_norm"))?,
                    ffn: Ffn::new(&l)?,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            shared: embedding(VOCAB, D_MODEL, m.pp("shared"))?,
            enc_pos: embedding(POSITIONS, D_MODEL, m.pp("encoder.embed_positions"))?,
            dec_pos: embedding(POSITIONS, D_MODEL, m.pp("decoder.embed_positions"))?,
            enc_norm: layer_norm(D_MODEL, EPS, m.pp("encoder.layernorm_embedding"))?,
            dec_norm: layer_norm(D_MODEL, EPS, m.pp("decoder.layernorm_embedding"))?,
            enc,
            dec,
            bias: vb.get((1, VOCAB), "final_logits_bias")?,
            device: vb.device().clone(),
        })
    }

    /// 낱말 번호들 + 위치 → 정규화. `ids`는 (묶음, 길이).
    fn embed(&self, ids: &Tensor, pos: &Embedding, norm: &LayerNorm) -> Result<Tensor> {
        let t = ids.dim(1)?;
        let p = Tensor::arange(POS_OFFSET, POS_OFFSET + t as u32, &self.device)?;
        norm.forward(&self.shared.forward(ids)?.broadcast_add(&pos.forward(&p)?)?)
    }

    /// 원문 하나를 읽은 결과 (1, 길이, 768).
    pub fn encode(&self, ids: &[u32]) -> Result<Tensor> {
        let x = Tensor::new(ids, &self.device)?.unsqueeze(0)?;
        let mut h = self.embed(&x, &self.enc_pos, &self.enc_norm)?;
        for l in &self.enc {
            h = l
                .attn_norm
                .forward(&(&h + l.attn.forward(&h, &h, false)?)?)?;
            h = l.ffn.forward(&h)?;
        }
        Ok(h)
    }

    /// 디코더 입력들(길이가 같아야 함)마다 자리별 다음 낱말 점수 (묶음, 길이, 30,000).
    pub fn logits(&self, encoded: &Tensor, dec: &[Vec<u32>]) -> Result<Tensor> {
        let b = dec.len();
        let t = dec[0].len();
        let flat: Vec<u32> = dec.iter().flatten().copied().collect();
        let x = Tensor::from_vec(flat, (b, t), &self.device)?;
        let enc = encoded
            .broadcast_as((b, encoded.dim(1)?, D_MODEL))?
            .contiguous()?;
        let mut h = self.embed(&x, &self.dec_pos, &self.dec_norm)?;
        for l in &self.dec {
            h = l
                .attn_norm
                .forward(&(&h + l.attn.forward(&h, &h, true)?)?)?;
            h = l
                .cross_norm
                .forward(&(&h + l.cross.forward(&h, &enc, false)?)?)?;
            h = l.ffn.forward(&h)?;
        }
        let out = h
            .reshape((b * t, D_MODEL))?
            .matmul(&self.shared.embeddings().t()?)?
            .broadcast_add(&self.bias)?;
        out.reshape((b, t, VOCAB))
    }
}

/// 자리마다 가장 높은 낱말.
pub fn argmax_rows(logits: &Tensor) -> Result<Vec<u32>> {
    logits.argmax(D::Minus1)?.to_vec1::<u32>()
}

pub fn load(model: &std::path::Path) -> Result<Bart> {
    // 받은 파일을 그대로 읽는다(복사하지 않음). 파일은 설치 때 해시로 확인했다.
    // SAFETY: 읽는 동안 이 파일 내용이 그 자리에서 바뀌면 안 된다. 설치(`install::fetch_to`)는 `.part`에 쓴 뒤
    // 이름을 바꿔 새 파일로 갈아 끼우고, 지우기(`install::uninstall`)는 파일을 지울 뿐이라 이미 연 내용은 그대로다.
    // 이 프로그램 밖에서 파일을 덮어쓰는 것까지는 막지 못한다.
    let vb = unsafe { VarBuilder::from_mmaped_safetensors(&[model], DType::F32, &Device::Cpu)? };
    Bart::load(vb)
}
