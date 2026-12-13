//! Host pipelines for title pipelines (decision 0007, step 3): the
//! title's graphics state with the translated shaders, under a root
//! signature of our own that the translated shaders' bindings define
//! (`larp_shader::emit`): per stage one block of root constants for the
//! user data, root views for the title's root views, static samplers for
//! the immediate samplers, and directly indexed heaps.

use std::ffi::{CStr, CString};
use std::sync::Arc;

use larp_shader::emit::{ROOT_CBV_SPACE, SAMPLER_SPACE, USER_DATA_SPACE, USER_TABLE_ENTRY, USER_TABLE_SHIFT};
use windows::Win32::Graphics::Direct3D::ID3DBlob;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::core::PCSTR;

use super::{Shader, Translated};
use crate::host::host;

/// A stream's graphics state, owned (the title's stream lives only for the
/// creation call). Subobjects the stream leaves out keep D3D12's defaults.
pub(crate) struct GraphicsState {
    blend: D3D12_BLEND_DESC,
    sample_mask: u32,
    rasterizer: D3D12_RASTERIZER_DESC,
    depth: D3D12_DEPTH_STENCIL_DESC,
    depth_bounds: bool,
    /// Input elements, their names pointing into `names`.
    inputs: Vec<D3D12_INPUT_ELEMENT_DESC>,
    names: Vec<CString>,
    strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE,
    pub(crate) topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE,
    pub(crate) targets: D3D12_RT_FORMAT_ARRAY,
    depth_format: DXGI_FORMAT,
    samples: DXGI_SAMPLE_DESC,
}

impl Default for GraphicsState {
    fn default() -> Self {
        let target = D3D12_RENDER_TARGET_BLEND_DESC {
            SrcBlend: D3D12_BLEND_ONE,
            DestBlend: D3D12_BLEND_ZERO,
            BlendOp: D3D12_BLEND_OP_ADD,
            SrcBlendAlpha: D3D12_BLEND_ONE,
            DestBlendAlpha: D3D12_BLEND_ZERO,
            BlendOpAlpha: D3D12_BLEND_OP_ADD,
            LogicOp: D3D12_LOGIC_OP_NOOP,
            RenderTargetWriteMask: D3D12_COLOR_WRITE_ENABLE_ALL.0 as u8,
            ..Default::default()
        };
        let keep = D3D12_DEPTH_STENCILOP_DESC {
            StencilFailOp: D3D12_STENCIL_OP_KEEP,
            StencilDepthFailOp: D3D12_STENCIL_OP_KEEP,
            StencilPassOp: D3D12_STENCIL_OP_KEEP,
            StencilFunc: D3D12_COMPARISON_FUNC_ALWAYS,
        };
        GraphicsState {
            blend: D3D12_BLEND_DESC {
                RenderTarget: [target; 8],
                ..Default::default()
            },
            sample_mask: u32::MAX,
            rasterizer: D3D12_RASTERIZER_DESC {
                FillMode: D3D12_FILL_MODE_SOLID,
                CullMode: D3D12_CULL_MODE_BACK,
                DepthClipEnable: true.into(),
                ..Default::default()
            },
            depth: D3D12_DEPTH_STENCIL_DESC {
                DepthEnable: true.into(),
                DepthWriteMask: D3D12_DEPTH_WRITE_MASK_ALL,
                DepthFunc: D3D12_COMPARISON_FUNC_LESS,
                StencilReadMask: 0xff,
                StencilWriteMask: 0xff,
                FrontFace: keep,
                BackFace: keep,
                ..Default::default()
            },
            depth_bounds: false,
            inputs: Vec::new(),
            names: Vec::new(),
            strip_cut: D3D12_INDEX_BUFFER_STRIP_CUT_VALUE_DISABLED,
            topology: D3D12_PRIMITIVE_TOPOLOGY_TYPE_UNDEFINED,
            targets: D3D12_RT_FORMAT_ARRAY::default(),
            depth_format: DXGI_FORMAT_UNKNOWN,
            samples: DXGI_SAMPLE_DESC {
                Count: 1,
                Quality: 0,
            },
        }
    }
}

/// Integer render target formats: D3D12 cannot blend into them.
fn integer_format(f: DXGI_FORMAT) -> bool {
    matches!(
        f,
        DXGI_FORMAT_R32G32B32A32_UINT
            | DXGI_FORMAT_R32G32B32A32_SINT
            | DXGI_FORMAT_R32G32B32_UINT
            | DXGI_FORMAT_R32G32B32_SINT
            | DXGI_FORMAT_R16G16B16A16_UINT
            | DXGI_FORMAT_R16G16B16A16_SINT
            | DXGI_FORMAT_R32G32_UINT
            | DXGI_FORMAT_R32G32_SINT
            | DXGI_FORMAT_R10G10B10A2_UINT
            | DXGI_FORMAT_R8G8B8A8_UINT
            | DXGI_FORMAT_R8G8B8A8_SINT
            | DXGI_FORMAT_R16G16_UINT
            | DXGI_FORMAT_R16G16_SINT
            | DXGI_FORMAT_R32_UINT
            | DXGI_FORMAT_R32_SINT
            | DXGI_FORMAT_R8G8_UINT
            | DXGI_FORMAT_R8G8_SINT
            | DXGI_FORMAT_R16_UINT
            | DXGI_FORMAT_R16_SINT
            | DXGI_FORMAT_R8_UINT
            | DXGI_FORMAT_R8_SINT
    )
}

/// The title's blend state as the host takes it: blending off on integer
/// render targets. The console ignores blending there, and titles leave it
/// on (the world sets it on an `R8_UINT` target), but D3D12 does not allow
/// it: vkd3d-proton refuses such a pipeline with `E_INVALIDARG` ("using
/// integer format is not supported"), and its draws are lost. With one
/// description for every target, each target gets its own copy so the
/// others keep theirs.
fn host_blend(blend: &D3D12_BLEND_DESC, targets: &D3D12_RT_FORMAT_ARRAY) -> D3D12_BLEND_DESC {
    let count = (targets.NumRenderTargets as usize).min(8);
    let per_target = blend.IndependentBlendEnable.as_bool();
    let blends = |i: usize| {
        blend.RenderTarget[if per_target { i } else { 0 }]
            .BlendEnable
            .as_bool()
    };
    if !(0..count).any(|i| integer_format(targets.RTFormats[i]) && blends(i)) {
        return *blend;
    }
    let mut host = *blend;
    if !per_target {
        host.IndependentBlendEnable = true.into();
        host.RenderTarget = [blend.RenderTarget[0]; 8];
    }
    for i in 0..count {
        if integer_format(targets.RTFormats[i]) {
            host.RenderTarget[i].BlendEnable = false.into();
        }
    }
    host
}

impl GraphicsState {
    /// Whether this graphics pipeline is a depth-tested 3D geometry pass
    /// (`DepthEnable` is true and a valid depth-stencil format is bound).
    /// Used by R-439 (`LARP_SELECTIVE_ASYNC_PSO=1`) to keep 2D/UI/post-process
    /// passes strictly synchronous while allowing 3D geometry PSOs to compile
    /// asynchronously.
    #[inline]
    pub(crate) fn is_depth_tested_geometry(&self) -> bool {
        self.depth.DepthEnable.as_bool() && self.depth_format != DXGI_FORMAT_UNKNOWN
    }

    /// Takes in one subobject of a stream: its type, then its data at +4
    /// (+8 for those holding pointers). Whether it took anything from it.
    ///
    /// # Safety
    /// `at` points at a whole subobject of type `kind`.
    pub(crate) unsafe fn read(&mut self, kind: u32, at: *const u8) -> bool {
        // SAFETY: the caller passes a whole subobject.
        unsafe {
            let data = at.add(4);
            match kind {
                8 => self.blend = data.cast::<D3D12_BLEND_DESC>().read_unaligned(),
                9 => self.sample_mask = data.cast::<u32>().read_unaligned(),
                10 => self.rasterizer = data.cast::<D3D12_RASTERIZER_DESC>().read_unaligned(),
                11 => {
                    self.depth = data.cast::<D3D12_DEPTH_STENCIL_DESC>().read_unaligned();
                    self.depth_bounds = false;
                }
                21 => {
                    let d = data.cast::<D3D12_DEPTH_STENCIL_DESC1>().read_unaligned();
                    self.depth_bounds = d.DepthBoundsTestEnable.as_bool();
                    self.depth = D3D12_DEPTH_STENCIL_DESC {
                        DepthEnable: d.DepthEnable,
                        DepthWriteMask: d.DepthWriteMask,
                        DepthFunc: d.DepthFunc,
                        StencilEnable: d.StencilEnable,
                        StencilReadMask: d.StencilReadMask,
                        StencilWriteMask: d.StencilWriteMask,
                        FrontFace: d.FrontFace,
                        BackFace: d.BackFace,
                    };
                }
                12 => {
                    let layout = at.add(8).cast::<D3D12_INPUT_LAYOUT_DESC>().read_unaligned();
                    if layout.pInputElementDescs.is_null() {
                        return false;
                    }
                    let elements = std::slice::from_raw_parts(
                        layout.pInputElementDescs,
                        layout.NumElements as usize,
                    );
                    self.names = elements
                        .iter()
                        .map(|e| CStr::from_ptr(e.SemanticName.0.cast()).to_owned())
                        .collect();
                    self.inputs = elements
                        .iter()
                        .zip(&self.names)
                        .map(|(e, name)| D3D12_INPUT_ELEMENT_DESC {
                            SemanticName: PCSTR(name.as_ptr().cast()),
                            Format: DXGI_FORMAT(
                                crate::resource::pc_format(e.Format.0 as u32) as i32
                            ),
                            ..*e
                        })
                        .collect();
                }
                13 => {
                    self.strip_cut =
                        D3D12_INDEX_BUFFER_STRIP_CUT_VALUE(data.cast::<i32>().read_unaligned())
                }
                14 => {
                    self.topology =
                        D3D12_PRIMITIVE_TOPOLOGY_TYPE(data.cast::<i32>().read_unaligned())
                }
                15 => {
                    self.targets = data.cast::<D3D12_RT_FORMAT_ARRAY>().read_unaligned();
                    for f in &mut self.targets.RTFormats {
                        f.0 = crate::resource::target_format(crate::resource::pc_format(
                            f.0 as u32,
                        )) as i32;
                    }
                }
                16 => {
                    let f = data.cast::<u32>().read_unaligned();
                    self.depth_format = DXGI_FORMAT(crate::resource::pc_format(f) as i32);
                }
                17 => self.samples = data.cast::<DXGI_SAMPLE_DESC>().read_unaligned(),
                _ => return false,
            }
        }
        true
    }

    pub(super) fn dual_source_blend(&mut self) {
        self.blend.IndependentBlendEnable = true.into();
        let [first, rest @ ..] = &mut self.blend.RenderTarget;
        first.SrcBlend = D3D12_BLEND_ONE;
        first.SrcBlendAlpha = D3D12_BLEND_ONE;
        first.DestBlend = D3D12_BLEND_SRC1_COLOR;
        first.DestBlendAlpha = D3D12_BLEND_SRC1_ALPHA;
        for target in rest {
            target.RenderTargetWriteMask = 0;
        }
    }

    /// The title also creates single-target versions of its deferred mesh passes.
    /// Only modify a separately reconstructed recipe. The original stays intact.
    pub(super) fn single_target_mesh(&mut self) -> bool {
        use windows::Win32::Graphics::Dxgi::Common::{
            DXGI_FORMAT_R8G8B8A8_UNORM as RGBA, DXGI_FORMAT_R8G8B8A8_UNORM_SRGB as SRGB,
            DXGI_FORMAT_R16G16_FLOAT as RG, DXGI_FORMAT_UNKNOWN as NONE,
        };
        if self.targets.NumRenderTargets != 6
            || self.depth_format != DXGI_FORMAT_D32_FLOAT_S8X24_UINT
            || self.samples.Count != 1
            || !matches!(self.depth.StencilWriteMask, 0 | 0xff)
            || !matches!(self.targets.RTFormats, [SRGB, RGBA, RGBA, RGBA, RGBA | RG, RGBA, NONE, NONE])
        {
            return false;
        }
        self.targets.NumRenderTargets = 1;
        self.targets.RTFormats[1..].fill(DXGI_FORMAT_UNKNOWN);
        self.depth_format = DXGI_FORMAT_D16_UNORM;
        true
    }

    /// Everything the state holds, as text: part of a pipeline's name in
    /// its blob on disk and of the key a title pipeline has across runs.
    pub(crate) fn describe(&self) -> String {
        let inputs: Vec<String> = self
            .inputs
            .iter()
            .zip(&self.names)
            .map(|(e, name)| {
                format!(
                    "{name:?} {} {} {} {} {} {}",
                    e.SemanticIndex, e.Format.0, e.InputSlot, e.AlignedByteOffset, e.InputSlotClass.0, e.InstanceDataStepRate
                )
            })
            .collect();
        let bounds = if self.depth_bounds {
            " depth-bounds"
        } else {
            ""
        };
        format!(
            "{:?} {} {:?} {:?}{bounds} {inputs:?} {} {} {:?} {} {:?}",
            self.blend,
            self.sample_mask,
            self.rasterizer,
            self.depth,
            self.strip_cut.0,
            self.topology.0,
            self.targets,
            self.depth_format.0,
            self.samples
        )
    }

    fn depth1(&self) -> D3D12_DEPTH_STENCIL_DESC1 {
        let d = &self.depth;
        D3D12_DEPTH_STENCIL_DESC1 {
            DepthEnable: d.DepthEnable,
            DepthWriteMask: d.DepthWriteMask,
            DepthFunc: d.DepthFunc,
            StencilEnable: d.StencilEnable,
            StencilReadMask: d.StencilReadMask,
            StencilWriteMask: d.StencilWriteMask,
            FrontFace: d.FrontFace,
            BackFace: d.BackFace,
            DepthBoundsTestEnable: self.depth_bounds.into(),
        }
    }

    /// The vertex buffer slots the input layout reads.
    fn slots(&self) -> u32 {
        self.inputs
            .iter()
            .fold(0, |m, e| m | 1 << e.InputSlot.min(31))
    }

    /// The input elements with their byte offsets worked out.
    fn elements(&self) -> Vec<Input> {
        let mut next = [0u32; 32];
        self.inputs
            .iter()
            .map(|e| {
                let slot = e.InputSlot.min(31) as usize;
                let format = e.Format.0 as u32;
                let offset = if e.AlignedByteOffset == D3D12_APPEND_ALIGNED_ELEMENT {
                    next[slot]
                } else {
                    e.AlignedByteOffset
                };
                let bytes = crate::resource::element(format).map_or(0, |(b, _)| b as u32);
                // Saturating: a catalog record can name an offset near
                // u32::MAX, which wrapped (or panicked in debug) here.
                next[slot] = offset.saturating_add(bytes);
                Input {
                    slot: slot as u32,
                    offset,
                    format,
                    per_instance: e.InputSlotClass == D3D12_INPUT_CLASSIFICATION_PER_INSTANCE_DATA,
                }
            })
            .collect()
    }
}

/// One input element: vertex buffer slot, byte offset, format.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Input {
    pub(crate) slot: u32,
    pub(crate) offset: u32,
    pub(crate) format: u32,
    pub(crate) per_instance: bool,
}

/// The console's own primitive topology types.
const RECTANGLES: i32 = 19;
const QUADS: i32 = 32;

/// One stage of a host pipeline and where its bindings go.
pub(crate) struct Stage {
    pub(crate) shader: Arc<Shader>,
    /// The root parameter of its user data, and its size in dwords.
    pub(crate) user_data: Option<(u32, u32)>,
    /// Root parameters of its root views: (title root parameter, ours).
    pub(crate) root_cbvs: Vec<(u8, u32)>,
    pub(crate) root_srvs: Vec<(u8, u32)>,
    /// Root UAVs: one-view tables.
    pub(crate) root_uavs: Vec<(u8, u32)>,
    /// The program walks structures by the sites table
    /// (`larp_shader::emit::sites::listed`) and binds no host structure
    /// view: what `crate::rt::walks_bound` is told of at each bind.
    pub(crate) walks_listed: bool,
    /// Its replacement picks structures from the view heap
    /// (`crate::shader_replace::heap_structures`): each bind keeps what the
    /// heap's structure slots show (`crate::rt::heap_structures`).
    pub(crate) heap_structures: bool,
    /// The stage runs its program's quad mask variant (`Shader::quad_translated`).
    pub(crate) quad: bool,
    /// Bitmask of title root slots `< 64` whose changes update `user_data`
    /// without altering tables (`USER_VIEW_BIAS` and root constants).
    pub(crate) user_slot_mask: u64,
    /// Bitmask of title root slots `< 64` bound via `root_cbvs` or title
    /// `root_srvs`.
    pub(crate) root_view_mask: u64,
    /// What a bind reads of the stage's program ([`Plan`]).
    pub(crate) plan: Arc<Plan>,
    /// Read masks that depend on the other stages of this pipeline.
    pub(crate) later_reads: Vec<Vec<u64>>,
}

/// Whether root SRV `slot` holds a layer-managed binding rather than a
/// title view.
pub(crate) fn is_internal_srv(slot: u8) -> bool {
    use larp_shader::emit::{SLOT_MEMORY, SLOT_SHIFTS, SLOT_STRIDES, SLOT_TABLES, sites};
    slot == SLOT_MEMORY
        || sites::is_rtas_slot(slot)
        || slot == SLOT_TABLES
        || slot == SLOT_STRIDES
        || slot == SLOT_SHIFTS
}

/// What a bind of a stage reads of its program alone, laid out once when
/// the host pipeline is made (`crate::draw`'s `bind` and `table_lists`).
pub(crate) struct Plan {
    pub(crate) user_words: Box<[UserWords]>,
    /// It reads its view tables through lists (`t<SLOT_TABLES>`).
    pub(crate) lists: bool,
    /// The shader still addresses some view-table words through a GPU SRV.
    pub(crate) lists_srv: bool,
    /// It reads title memory by address (`t<SLOT_MEMORY>`); it traces a
    /// host structure (a structure view's root SRV).
    pub(crate) memory: bool,
    pub(crate) structures: bool,
    /// The root SRV slots whose raw view's early bytes the shader adds
    /// (`USER_VIEW_BIAS`), one bit per slot.
    pub(crate) biased: [u64; 4],
    /// The user-data entry that holds structure view k's title address:
    /// (root parameter, dword).
    pub(crate) structure_user: [Option<(u8, u32)>; larp_shader::emit::sites::RTAS_VIEWS as usize],
    /// The used-resource entries read through tables.
    pub(crate) table_used: Vec<larp_shader::UsedResource>,
    /// The tables whose user-data dword the stage reads or whose entries it
    /// names, by root parameter in order.
    pub(crate) tables: Vec<TablePlan>,
    /// One per table when every view table uses only fixed reads, otherwise empty.
    pub(crate) fixed_tables: Box<[FixedTable]>,
}

/// Contiguous title constants become a slice copy. The other words retain
/// their emission order, including repeated destinations in replacement shaders.
pub(crate) enum UserWords {
    Constants { slot: u8, src: u32, dst: u32, len: u32 },
    Table { slot: u8, dst: u32 },
    ViewBias { slot: u8, dst: u32 },
    Host { kind: u32, slot: u8, dword: u32, dst: u32 },
    Root(larp_shader::emit::UserData),
}

impl UserWords {
    fn plan(words: &[larp_shader::emit::UserData]) -> Box<[Self]> {
        use larp_shader::RootType;
        use larp_shader::emit::USER_VIEW_BIAS;
        let mut ops = Vec::new();
        for &word in words {
            let larp_shader::emit::UserData { index: dst, slot, root, dword } = word;
            if root == RootType::Constants
                && let Some(Self::Constants { slot: previous, src, dst: first, len }) = ops.last_mut()
                && *previous == slot
                && src.checked_add(*len) == Some(dword)
                && first.checked_add(*len) == Some(dst)
            {
                *len += 1;
                continue;
            }
            ops.push(match root {
                RootType::Constants => Self::Constants { slot, src: dword, dst, len: 1 },
                RootType::Table => Self::Table { slot, dst },
                RootType::Other(USER_VIEW_BIAS) => Self::ViewBias { slot, dst },
                RootType::Other(kind) => Self::Host { kind, slot, dword, dst },
                _ => Self::Root(word),
            });
        }
        ops.into_boxed_slice()
    }
}

/// One table of a [`Plan`].
pub(crate) struct TablePlan {
    pub(crate) slot: u8,
    /// Table entry, user-data destination and whether to bind its byte bias.
    pub(crate) inline_entries: Vec<(u32, u32, bool)>,
    /// Its used-resource entries.
    pub(crate) used: Vec<larp_shader::UsedResource>,
    /// The kind the stage names entry k as (its first used-resource entry
    /// there), for k up to the highest entry it names.
    pub(crate) named: Vec<Option<larp_shader::ResourceType>>,
    /// The entries it names, a bit each (entry k: bit k % 64 of word
    /// k / 64): what a bind tests a list's owed entries against.
    pub(crate) named_bits: Vec<u64>,
    /// The views it picks by a root constant (`root_indexed_views`).
    pub(crate) indexed: Vec<larp_shader::resource::RootIndexedView>,
    /// The entries the shader moves halves through (`half_views`), in order,
    /// each once; and their dwords as the shader gives them.
    pub(crate) halves: Vec<u32>,
    pub(crate) half_dwords: Vec<u32>,
    /// The entries whose dword the shader takes as a view's slot alone
    /// (`slot_views`), as bits (entry k is bit k % 64 of word k / 64);
    /// `every_slot`: every entry of the table. At the others a buffer
    /// view's bytes may be named by their place.
    pub(crate) slot_bits: Vec<u64>,
    pub(crate) every_slot: bool,
    /// The constant views in the table the shader reads (`constant_reads`):
    /// dword of the view, end of its reads at fixed offsets, reads at
    /// computed ones. Diagnostics builds.
    #[cfg(feature = "diagnostics")]
    pub(crate) constant_reads: Vec<(u32, u32, u32)>,
}

/// A fixed read set fits two words for the common lighting and water tables.
/// Keep the slot, reach, reads and intersection with slot-only views together.
/// Descriptor records, their layout and their lifetime still come from the live table.
pub(crate) struct FixedTable {
    pub(crate) slot: u8,
    pub(crate) reach: u8,
    pub(crate) every_slot: bool,
    named: [u64; 2],
    pub(crate) views: [u64; 2],
}

impl FixedTable {
    fn of(table: &TablePlan) -> Option<Self> {
        if table.named.len() > 128 || !table.indexed.is_empty() || !table.half_dwords.is_empty()
            || !table.inline_entries.is_empty()
        {
            return None;
        }
        let mut named = [0; 2];
        named[..table.named_bits.len()].copy_from_slice(&table.named_bits);
        let mut views = named;
        if !table.every_slot {
            for (index, word) in views.iter_mut().enumerate() {
                *word &= table.slot_bits.get(index).copied().unwrap_or(0);
            }
        }
        Some(Self { slot: table.slot, reach: table.named.len() as u8, every_slot: table.every_slot, named, views })
    }

    #[inline]
    pub(crate) fn named_bits(&self) -> &[u64] {
        &self.named[..usize::from(self.reach).div_ceil(64)]
    }

    fn for_stage(tables: &[TablePlan]) -> Box<[Self]> {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if cfg!(feature = "diagnostics") || !*ENABLED.get_or_init(|| {
            std::env::var_os("LARP_COMPACT_STAGE_TABLES").is_none_or(|v| v == "1")
        }) {
            return Box::default();
        }
        tables.iter().map(Self::of).collect::<Option<Box<[_]>>>().unwrap_or_default()
    }
}

impl Plan {
    fn shared(t: &Translated) -> Arc<Plan> {
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if *ENABLED.get_or_init(|| std::env::var_os("LARP_CACHE_SHADER_BIND_PLANS").is_some_and(|value| value == "1")) {
            t.bind_plan.get_or_init(|| Arc::new(Self::of(t))).clone()
        } else {
            Arc::new(Self::of(t))
        }
    }

    fn of(t: &Translated) -> Plan {
        use larp_shader::RootType;
        use larp_shader::emit::{SLOT_MEMORY, SLOT_TABLES, USER_VIEW_BIAS, sites};
        let host = &t.host;
        let mut biased = [0u64; 4];
        for u in host.user_data.iter().filter(|u| u.root == RootType::Other(USER_VIEW_BIAS)) {
            biased[usize::from(u.slot / 64)] |= 1 << (u.slot % 64);
        }
        let mut structure_user = [None; sites::RTAS_VIEWS as usize];
        for (k, user) in structure_user.iter_mut().enumerate() {
            *user = host
                .user_data
                .iter()
                .find(|u| u.root == RootType::Other(sites::USER_RTAS + k as u32))
                .map(|u| (u.slot, u.dword));
        }
        let table_used: Vec<_> = t.used.iter().filter(|u| u.root == RootType::Table).copied().collect();
        let mut slots: Vec<u8> = host
            .user_data
            .iter()
            .filter(|u| matches!(u.root, RootType::Table | RootType::Other(USER_TABLE_ENTRY | USER_TABLE_SHIFT)))
            .map(|u| u.slot)
            .chain(table_used.iter().map(|u| u.slot))
            .collect();
        slots.sort_unstable();
        slots.dedup();
        let tables: Vec<_> = slots
            .into_iter()
            .map(|slot| {
                let used: Vec<_> = table_used.iter().filter(|u| u.slot == slot).copied().collect();
                let mut named = Vec::new();
                for u in &used {
                    let k = (u.table_offset_dwords / 8) as usize;
                    if named.len() <= k {
                        named.resize(k + 1, None);
                    }
                    named[k].get_or_insert(u.kind);
                }
                let inline_entries: Vec<_> = host.user_data.iter()
                    .filter(|u| matches!(u.root, RootType::Other(USER_TABLE_ENTRY | USER_TABLE_SHIFT)) && u.slot == slot)
                    .map(|u| (u.dword, u.index, u.root == RootType::Other(USER_TABLE_SHIFT)))
                    .collect();
                for &(k, _, _) in &inline_entries {
                    if named.len() <= k as usize {
                        named.resize(k as usize + 1, None);
                    }
                }
                let mut named_bits = vec![0u64; named.len().div_ceil(64)];
                for (k, _) in named.iter().enumerate().filter(|(_, kind)| kind.is_some()) {
                    named_bits[k / 64] |= 1 << (k % 64);
                }
                for &(k, _, _) in &inline_entries {
                    named_bits[k as usize / 64] |= 1 << (k % 64);
                }
                let half_dwords: Vec<u32> = host.half_views.iter().filter(|h| h.0 == slot).map(|h| h.1).collect();
                let mut halves: Vec<u32> = half_dwords.iter().map(|d| d / 8).collect();
                halves.sort_unstable();
                halves.dedup();
                TablePlan {
                    slot,
                    inline_entries,
                    used,
                    named,
                    named_bits,
                    indexed: host.root_indexed_views.iter().filter(|v| v.table_slot == slot).copied().collect(),
                    halves,
                    half_dwords,
                    slot_bits: {
                        let mut bits = Vec::new();
                        for v in host.slot_views.iter().filter(|v| v.0 == slot && v.1 != larp_shader::emit::EVERY_ENTRY) {
                            let at = v.1 as usize / 64;
                            if bits.len() <= at {
                                bits.resize(at + 1, 0u64);
                            }
                            bits[at] |= 1 << (v.1 % 64);
                        }
                        bits
                    },
                    every_slot: host.slot_views.contains(&(slot, larp_shader::emit::EVERY_ENTRY)),
                    #[cfg(feature = "diagnostics")]
                    constant_reads: host
                        .constant_reads
                        .iter()
                        .filter(|r| r.0 == slot)
                        .map(|&(_, dword, end, computed)| (dword, end, computed))
                        .collect(),
                }
            })
            .collect();
        Plan {
            user_words: if crate::draw::planned_user_words_enabled() {
                UserWords::plan(&host.user_data)
            } else {
                Box::default()
            },
            lists: host.root_srvs.contains(&SLOT_TABLES)
                || host.user_data.iter().any(|u| matches!(u.root, RootType::Other(USER_TABLE_ENTRY | USER_TABLE_SHIFT))),
            lists_srv: host.root_srvs.contains(&SLOT_TABLES),
            memory: host.root_srvs.contains(&SLOT_MEMORY),
            structures: host.root_srvs.iter().any(|&s| sites::is_rtas_slot(s)),
            biased,
            structure_user,
            table_used,
            fixed_tables: FixedTable::for_stage(&tables),
            tables,
        }
    }

    /// Whether the shader adds the early bytes of root SRV `slot`'s raw view.
    pub(crate) fn biased(&self, slot: u8) -> bool {
        self.biased[usize::from(slot / 64)] & 1 << (slot % 64) != 0
    }
}

impl Stage {
    pub(crate) fn translated(&self) -> &Translated {
        if self.quad { self.shader.quad_translated() } else { self.shader.translated() }
            .expect("host pipelines are made from translated shaders")
    }
}

/// Distinguish first use from a slow rebind to an already active object.
/// Count actual title binds before Tracy attaches as well. Startup prebinds
/// use their private list directly and never increment this count.
pub(crate) struct MeshBindClock {
    ordinal: std::sync::atomic::AtomicU64,
    completed: std::sync::atomic::AtomicU64,
    late: bool,
    trace: bool,
}

impl MeshBindClock {
    pub(crate) fn late_probe() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| !cfg!(feature = "diagnostics")
            && std::env::var_os("LARP_MESH_LATE_PROBE").is_some_and(|v| v == "1"))
    }

    fn selected(stages: &[Stage], quad: bool) -> Option<Box<Self>> {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        let trace = *ON.get_or_init(|| std::env::var_os("LARP_MESH_BIND_CLOCK").is_some_and(|v| v == "1"))
            && matches!(stages.last().map(|s| s.shader.hash.as_str()),
                Some("4fb658bc796985d3" | "1af4a50c7fb40c97" | "4cde906781d9b043"));
        let late = Self::late_probe() && !quad && matches!(stages, [m, p]
            if m.shader.hash == "5a801f1f568c7abd" && p.shader.hash == "4fb658bc796985d3");
        (trace || late).then(|| Box::new(Self {
            ordinal: Default::default(), completed: Default::default(), late, trace,
        }))
    }

    pub(crate) fn late_target(&self) -> bool {
        self.late
    }

    // Only an idle hint. The title never waits on a private probe.
    pub(crate) fn late_ordinal(&self) -> Option<u64> {
        use std::sync::atomic::Ordering::Acquire;
        let done = self.completed.load(Acquire);
        (self.late && self.ordinal.load(Acquire) == done).then_some(done)
    }

    pub(crate) fn cycles() -> Option<u64> {
        #[link(name = "kernel32", kind = "raw-dylib")]
        unsafe extern "system" {
            fn QueryThreadCycleTime(thread: *mut std::ffi::c_void, cycles: *mut u64) -> i32;
        }
        let mut n = 0;
        // SAFETY: the current thread pseudo-handle and a writable counter.
        let ok = unsafe { QueryThreadCycleTime(windows_sys::Win32::System::Threading::GetCurrentThread(), &mut n) };
        (ok != 0).then_some(n)
    }

    pub(crate) fn start(&self) -> (u64, Option<u64>, std::time::Instant) {
        let ordinal = self.ordinal.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
        (ordinal, if self.trace { Self::cycles() } else { None }, std::time::Instant::now())
    }

    pub(crate) fn finish(p: &HostPipeline, start: (u64, Option<u64>, std::time::Instant), bundled: bool) {
        use windows::core::Interface;
        let (ordinal, before, at) = start;
        let ns = at.elapsed().as_nanos() as u64;
        let Some(clock) = p.mesh_clock.as_ref() else { return };
        if clock.late {
            clock.completed.fetch_add(1, std::sync::atomic::Ordering::Release);
        }
        if ordinal > 2 && ns < 60_000 {
            return;
        }
        let cycles = before.and_then(|a| Self::cycles()?.checked_sub(a));
        let shader = p.stages.last().map_or("none", |s| s.shader.hash.as_str());
        let pso = p.pso.as_raw() as usize;
        if ordinal <= 2 {
            tracing::info!(shader, pso, ordinal, bundled, ns, ?cycles, frame = crate::frame::current(), "first mesh binds");
        } else if clock.late {
            tracing::info!(shader, pso, ordinal, ns, ?cycles, frame = crate::frame::current(), "late mesh title bind");
        }
        if larp_tracy::connected() {
            let z = larp_tracy::zone!("draw: mesh bind ordinal");
            z.text(format_args!("{shader} {pso:x} {ordinal} {bundled} {ns} {}", cycles.unwrap_or(0)));
        }
    }
}

/// Immutable and private to one host PSO. No arguments, roots, heaps or
/// GPU addresses are recorded, so a closed list can be used concurrently.
pub(crate) struct MeshStateBundle {
    pub(crate) commands: ID3D12GraphicsCommandList,
    pub(crate) allocator: ID3D12CommandAllocator,
}

fn mesh_state_bundle(
    device: &ID3D12Device, pso: &ID3D12PipelineState, stages: &[Stage], quad: bool,
) -> Option<Box<MeshStateBundle>> {
    let [mesh, pixel] = stages else { return None };
    let pair = (mesh.shader.hash.as_str(), pixel.shader.hash.as_str());
    if !matches!(
        pair,
        ("04b9be3756e8f41c", "1af4a50c7fb40c97")
            | ("5a801f1f568c7abd", "4fb658bc796985d3")
            | ("8c8f0165ddd5199d", "4cde906781d9b043")
    ) {
        return None;
    }
    static MODE: std::sync::OnceLock<(bool, bool)> = std::sync::OnceLock::new();
    let &(enabled, clock) = MODE.get_or_init(|| {
        let on = |key| std::env::var_os(key).is_some_and(|v| v == "1");
        (!cfg!(feature = "diagnostics") && on("LARP_MESH_STATE_BUNDLES"), on("LARP_INDIRECT_CLOCK"))
    });
    let record = || -> windows::core::Result<_> {
        // SAFETY: new allocator and list of the same type. The parent
        // pipeline and every list using it retain these objects and the PSO.
        unsafe {
            let ty = D3D12_COMMAND_LIST_TYPE_BUNDLE;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(ty)?;
            let commands: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, ty, &allocator, None::<&ID3D12PipelineState>)?;
            commands.SetPipelineState(pso);
            commands.Close()?;
            Ok(Box::new(MeshStateBundle { commands, allocator }))
        }
    };
    let bundle = if enabled {
        record().map_err(|error| tracing::warn!(%error, ?pair, "mesh state bundle refused")).ok()
    } else {
        None
    };
    if clock {
        tracing::info!(
            ?pair, quad, pso = ?windows::core::Interface::as_raw(pso), frame = crate::frame::current(),
            bundled = bundle.is_some(), "mesh state PSO ready"
        );
    }
    bundle
}

pub(crate) struct HostPipeline {
    /// A compute pipeline (else graphics).
    pub(crate) compute: bool,
    /// A mesh pipeline (graphics without vertex input).
    pub(crate) mesh: bool,
    pub(crate) mesh_state: Option<Box<MeshStateBundle>>,
    pub(crate) mesh_clock: Option<Box<MeshBindClock>>,
    pub(crate) pso: ID3D12PipelineState,
    pub(crate) root: ID3D12RootSignature,
    /// Vertex, then pixel stage, or the compute stage.
    pub(crate) stages: Vec<Stage>,
    /// The vertex buffer slots it reads (bit per slot).
    pub(crate) slots: u32,
    pub(crate) inputs: Vec<Input>,
    /// Has the geometry stage that completes the console's rectangles
    /// (`larp_shader::emit::rect_list_gs`): its rectangle draws go out
    /// as the title gives them, three vertices a rectangle.
    pub(crate) rects: bool,
    /// Its shaders, for reports of slow submissions.
    pub(crate) name: String,
    /// Its depth, stencil, cull and blend state in short, for the frame
    /// listing (empty for compute).
    #[cfg_attr(not(feature = "diagnostics"), allow(dead_code))]
    pub(crate) state: String,
    /// The title's sample count and sample mask for it (1 and all enabled for
    /// compute): what the quad sample mask is compared with
    /// (`crate::draw::State::quad_class`).
    pub(crate) samples: u32,
    pub(crate) sample_mask: u32,
    /// A quad mask variant (`super::quad_pipeline`) of a title pipeline with
    /// no pixel stage, which it was given (`super::quad_mask_stage`).
    pub(crate) quad_stage: bool,
    /// Precomputed immutables for `can_reuse_bind` and `can_partial_bind` (O(1) per-draw load).
    pub(crate) reuse_bind: bool,
    pub(crate) partial_bind: bool,
    /// Fixed launch metadata for direct and indirect compute dispatch.
    pub(crate) dispatch: Option<Dispatch>,
    /// What the card's time spent in it goes under (`crate::cardzones::pipeline`): made at its
    /// first mark and kept for the run.
    pub(crate) card_name: std::sync::OnceLock<&'static str>,
}

pub(crate) struct Dispatch {
    pub(crate) threads: Option<[u32; 3]>,
    pub(crate) base: Option<(u32, u32)>,
    pub(crate) bound: Option<crate::indirect::Bound>,
}

impl Dispatch {
    fn of(stage: &Stage) -> Self {
        let translated = stage.translated();
        let threads = translated.threads.filter(|group| !group.contains(&0));
        let base = stage.user_data.and_then(|(param, _)| {
            translated.host.user_data.iter()
                .find(|word| word.root == larp_shader::RootType::Other(larp_shader::emit::USER_GROUP_BASE))
                .map(|word| (param, word.index))
        });
        let bound = base.and_then(|_| crate::indirect::bounded(&stage.shader.hash));
        Self { threads, base, bound }
    }
}

/// Logs a pipeline that gets no host pipeline, once per reason.
fn refuse(reason: &'static str, shaders: &[Arc<Shader>]) -> Option<HostPipeline> {
    static SEEN: std::sync::Mutex<Vec<&str>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if !seen.contains(&reason) {
        seen.push(reason);
        tracing::warn!(?shaders, "host pipeline: none for this pipeline, {reason}");
    }
    None
}

impl HostPipeline {
    fn plan_shared_reads(stages: &mut [Stage]) {
        use larp_shader::{ResourceType, RootType};
        static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        if stages.len() < 2 || cfg!(feature = "diagnostics")
            || !*ENABLED.get_or_init(|| {
                std::env::var_os("LARP_PIPELINE_SHARED_TABLE_READS").is_some_and(|value| value == "1")
            })
            || stages.iter().any(|stage| {
                let program = stage.translated();
                program.stores || program.stores_images || stage.plan.memory || stage.plan.structures
                    || !stage.root_uavs.is_empty()
                    || program.used.iter().any(|used| used.root == RootType::Table && used.kind == ResourceType::Uav)
            })
        {
            return;
        }
        for index in 0..stages.len() - 1 {
            let (through, later) = stages.split_at_mut(index + 1);
            let stage = &mut through[index];
            if !stage.plan.lists {
                continue;
            }
            let mut masks = Vec::with_capacity(stage.plan.tables.len());
            for table in &stage.plan.tables {
                let mut reads = Vec::new();
                for later_stage in later.iter().filter(|stage| stage.plan.lists) {
                    let Some(later_table) = later_stage.plan.tables.iter().find(|other| other.slot == table.slot) else { continue };
                    if reads.len() < later_table.named_bits.len() {
                        reads.resize(later_table.named_bits.len(), 0);
                    }
                    for (shared, next) in reads.iter_mut().zip(&later_table.named_bits) {
                        *shared |= next;
                    }
                }
                for (shared, own) in reads.iter_mut().zip(&table.named_bits) {
                    *shared &= !own;
                }
                while reads.last() == Some(&0) {
                    reads.pop();
                }
                masks.push(reads);
            }
            stage.later_reads = masks;
        }
    }

    fn compute_bind_flags(compute: bool, stages: &[Stage]) -> (bool, bool) {
        let reuse = stages.iter().all(|stage| {
            let program = stage.translated();
            !program.stores
                && !stage.plan.memory
                && !stage.plan.structures
                && !stage.walks_listed
                && !stage.heap_structures
                && stage.root_uavs.is_empty()
                && (!compute || (!program.stores_images
                    && stage.root_srvs.iter().all(|&(slot, _)| slot != larp_shader::emit::SLOT_STRIDES)
                    && program.used.iter().all(|used| used.kind != larp_shader::ResourceType::Uav)))
        });
        let partial = !compute && reuse
            && stages
                .iter()
                .all(|stage| stage.plan.tables.iter().all(|table| table.indexed.is_empty()));
        (reuse, partial)
    }

    /// Whether consecutive draws or dispatches using this pipeline with unchanged
    /// host list, bindings, descriptors, and buffers can safely reuse the
    /// prior `State::bind` setup without re-recording root arguments or
    /// scanning descriptor tables.
    #[inline(always)]
    pub(crate) fn can_reuse_bind(&self) -> bool {
        self.reuse_bind
    }

    /// Whether a cached graphics bind can apply partial root constant and
    /// root CBV/SRV updates without rescanning descriptor tables.
    #[inline(always)]
    pub(crate) fn can_partial_bind(&self) -> bool {
        self.partial_bind
    }

    /// A host pipeline for vertex and pixel shaders with the graphics
    /// state `g`, or for one compute shader. With `quad`, the quad mask
    /// variant of the graphics one (`super::quad_pipeline`).
    pub(crate) fn new(shaders: &[Arc<Shader>], g: Option<&GraphicsState>, quad: bool) -> Option<HostPipeline> {
        let _zone = larp_tracy::zone!("host pipeline", "{shaders:?}");
        // For the report when the host device is removed: what this thread
        // has on disk from here on.
        super::blobs::label(format!("{shaders:?}"));
        let find = |stage| shaders.iter().find(|s| s.stage == stage);
        let compute = match shaders {
            [cs] if cs.stage == "compute" => Some(cs),
            _ => None,
        };
        if compute.is_none()
            && shaders
                .iter()
                .any(|s| !matches!(s.stage, "vertex" | "pixel" | "mesh"))
        {
            return refuse(
                "only vertex, mesh, pixel and compute stages are translated",
                shaders,
            );
        }
        let mesh = find("mesh");
        if quad && compute.is_some() {
            return refuse("a quad mask variant of a compute pipeline", shaders);
        }
        // The variant's pixel stage where the pipeline has none.
        let quad_stage = match (quad, find("pixel"), mesh.or(find("vertex"))) {
            (true, None, Some(first)) => Some(super::quad_mask_stage(first)?),
            _ => None,
        };
        // Each stage, and whether it runs its program's quad mask variant.
        let stages = if let Some(cs) = compute {
            vec![(cs, D3D12_SHADER_VISIBILITY_ALL, false)]
        } else {
            let first = match (mesh, find("vertex")) {
                (Some(ms), _) => (ms, D3D12_SHADER_VISIBILITY_MESH, false),
                (None, Some(vs)) => (vs, D3D12_SHADER_VISIBILITY_VERTEX, false),
                (None, None) => return refuse("no vertex or mesh shader", shaders),
            };
            let mut stages = vec![first];
            stages.extend(find("pixel").map(|ps| (ps, D3D12_SHADER_VISIBILITY_PIXEL, quad)));
            stages.extend(quad_stage.as_ref().map(|ps| (ps, D3D12_SHADER_VISIBILITY_PIXEL, false)));
            stages
        };
        if mesh.is_some() && !host()?.mesh_shaders() {
            return refuse("the host GPU has no mesh shaders (or no shader model 6.6)", shaders);
        }
        fn translation(s: &Shader, quad: bool) -> Option<&Translated> {
            if quad { s.quad_translated() } else { s.translated() }
        }
        for &(s, _, quad) in &stages {
            translation(s, quad)?;
        }
        let host = host()?;

        // The root signature the translated shaders' bindings define.
        let mut params: Vec<D3D12_ROOT_PARAMETER1> = Vec::new();
        // The ranges table parameters point at, alive until the root
        // signature is made.
        let mut ranges: Vec<Box<D3D12_DESCRIPTOR_RANGE1>> = Vec::new();
        let mut samplers = Vec::new();
        let mut bound = Vec::new();
        // Where the driver keeps the static samplers (`super::samplers`).
        let mut places = Vec::new();
        for &(shader, visibility, quad) in &stages {
            let translated = translation(shader, quad)?;
            let t = &translated.host;
            let user_slot_mask = t.user_data.iter().fold(0u64, |mask, u| {
                if u.slot < 64
                    && (u.root == larp_shader::RootType::Other(larp_shader::emit::USER_VIEW_BIAS)
                        || !matches!(u.root, larp_shader::RootType::Table | larp_shader::RootType::Other(_)))
                {
                    mask | (1u64 << u.slot)
                } else {
                    mask
                }
            });
            let root_view_mask = t.root_cbvs.iter().fold(0u64, |mask, &s| {
                if s < 64 { mask | (1u64 << s) } else { mask }
            }) | t.root_srvs.iter().fold(0u64, |mask, &s| {
                if s < 64 && !is_internal_srv(s) { mask | (1u64 << s) } else { mask }
            });
            let mut stage = Stage {
                shader: shader.clone(),
                user_data: None,
                root_cbvs: Vec::new(),
                root_srvs: Vec::new(),
                root_uavs: Vec::new(),
                walks_listed: !t.root_srvs.iter().any(|&s| larp_shader::emit::sites::is_rtas_slot(s))
                    && u64::from_str_radix(&shader.hash, 16).is_ok_and(larp_shader::emit::sites::listed),
                heap_structures: translated.replaced && crate::shader_replace::heap_structures(&shader.hash),
                quad,
                user_slot_mask,
                root_view_mask,
                plan: Plan::shared(translated),
                later_reads: Vec::new(),
            };
            let dwords = t.user_data_dwords();
            if dwords > 0 {
                stage.user_data = Some((params.len() as u32, dwords));
                params.push(D3D12_ROOT_PARAMETER1 {
                    ParameterType: D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS,
                    Anonymous: D3D12_ROOT_PARAMETER1_0 {
                        Constants: D3D12_ROOT_CONSTANTS {
                            ShaderRegister: 0,
                            RegisterSpace: USER_DATA_SPACE,
                            Num32BitValues: dwords,
                        },
                    },
                    ShaderVisibility: visibility,
                });
            }
            for (slots, kind, out) in [
                (
                    &t.root_cbvs,
                    D3D12_ROOT_PARAMETER_TYPE_CBV,
                    &mut stage.root_cbvs,
                ),
                (
                    &t.root_srvs,
                    D3D12_ROOT_PARAMETER_TYPE_SRV,
                    &mut stage.root_srvs,
                ),
                (
                    &t.root_uavs,
                    D3D12_ROOT_PARAMETER_TYPE_UAV,
                    &mut stage.root_uavs,
                ),
            ] {
                for &slot in slots {
                    let uav = kind == D3D12_ROOT_PARAMETER_TYPE_UAV;
                    // A one-view table: the title's root UAVs, a view of
                    // the buffer's host copy whose size bounds the shader's
                    // writes, and our table lists (`SLOT_TABLES`), which the
                    // view of the scratch chunk bounds. Everything else is a
                    // root descriptor: the title's root SRVs and constant
                    // views, at their bytes in the host copy
                    // (`crate::draw`), and ours (the tables of strides and
                    // of raw view shifts, the directory of title memory by
                    // address and its fault notes, ray tracing's).
                    let tabled = if uav {
                        !(slot == larp_shader::emit::SLOT_FAULTS
                            || slot == larp_shader::emit::sites::SLOT_RT_COUNTS
                            || crate::rt::is_positions_slot(slot))
                    } else {
                        kind == D3D12_ROOT_PARAMETER_TYPE_SRV && slot == larp_shader::emit::SLOT_TABLES
                    };
                    if tabled {
                        ranges.push(Box::new(D3D12_DESCRIPTOR_RANGE1 {
                            RangeType: if uav {
                                D3D12_DESCRIPTOR_RANGE_TYPE_UAV
                            } else {
                                D3D12_DESCRIPTOR_RANGE_TYPE_SRV
                            },
                            NumDescriptors: 1,
                            BaseShaderRegister: u32::from(slot),
                            RegisterSpace: ROOT_CBV_SPACE,
                            Flags: D3D12_DESCRIPTOR_RANGE_FLAG_DESCRIPTORS_VOLATILE
                                | D3D12_DESCRIPTOR_RANGE_FLAG_DATA_VOLATILE,
                            OffsetInDescriptorsFromTableStart: 0,
                        }));
                        let range: *const D3D12_DESCRIPTOR_RANGE1 = &**ranges.last()?;
                        out.push((slot, params.len() as u32));
                        params.push(D3D12_ROOT_PARAMETER1 {
                            ParameterType: D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE,
                            Anonymous: D3D12_ROOT_PARAMETER1_0 {
                                DescriptorTable: D3D12_ROOT_DESCRIPTOR_TABLE1 {
                                    NumDescriptorRanges: 1,
                                    pDescriptorRanges: range,
                                },
                            },
                            ShaderVisibility: visibility,
                        });
                        continue;
                    }
                    out.push((slot, params.len() as u32));
                    params.push(D3D12_ROOT_PARAMETER1 {
                        ParameterType: kind,
                        Anonymous: D3D12_ROOT_PARAMETER1_0 {
                            Descriptor: D3D12_ROOT_DESCRIPTOR1 {
                                ShaderRegister: u32::from(slot),
                                RegisterSpace: ROOT_CBV_SPACE,
                                Flags: D3D12_ROOT_DESCRIPTOR_FLAG_DATA_VOLATILE,
                            },
                        },
                        ShaderVisibility: visibility,
                    });
                }
            }
            places.extend(super::samplers::places(&host.device, &t.static_samplers));
            for (n, s) in t.static_samplers.iter().enumerate() {
                samplers.push(D3D12_STATIC_SAMPLER_DESC {
                    Filter: D3D12_FILTER(s.filter as i32),
                    AddressU: D3D12_TEXTURE_ADDRESS_MODE(s.address[0] as i32),
                    AddressV: D3D12_TEXTURE_ADDRESS_MODE(s.address[1] as i32),
                    AddressW: D3D12_TEXTURE_ADDRESS_MODE(s.address[2] as i32),
                    MipLODBias: s.mip_lod_bias,
                    MaxAnisotropy: s.max_anisotropy,
                    ComparisonFunc: D3D12_COMPARISON_FUNC(s.comparison as i32),
                    BorderColor: D3D12_STATIC_BORDER_COLOR(s.border as i32),
                    MinLOD: s.min_lod,
                    MaxLOD: s.max_lod,
                    ShaderRegister: n as u32,
                    RegisterSpace: SAMPLER_SPACE,
                    ShaderVisibility: visibility,
                });
            }
            bound.push(stage);
        }
        let (root, mut root_blob) = match root_signature(&host.device, &params, &samplers, compute.is_some()) {
            Ok(root) => root,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host root signature: refused");
                return None;
            }
        };
        // Only names the cached blobs from here on.
        root_blob.extend(places);
        let dxil = |i: usize| {
            stages.get(i).and_then(|&(s, _, quad)| translation(s, quad)).map_or(&[][..], |t| &t.host.dxil[..])
        };
        let code = |i: usize| {
            let bytes = dxil(i);
            if bytes.is_empty() {
                D3D12_SHADER_BYTECODE::default()
            } else {
                D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() }
            }
        };
        if compute.is_some() {
            let desc = D3D12_COMPUTE_PIPELINE_STATE_DESC {
                // SAFETY: a borrowed pointer the description never releases.
                pRootSignature: unsafe { std::mem::transmute_copy(&root) },
                CS: code(0),
                ..Default::default()
            };
            let name = super::blobs::name("compute", &root_blob, &[dxil(0)], "");
            // Before the host compiles it: a crash in the driver's compiler
            // leaves this line without the "made" line after it.
            tracing::trace!(?shaders, "host pipeline: creating");
            let made = super::blobs::pipeline(
                &name,
                "compute",
                // SAFETY: the description points at live data; the cached
                // blob outlives the call.
                |cached| unsafe {
                    host.device.CreateComputePipelineState(&*with_cached(&desc, cached, |d, c| d.CachedPSO = c))
                },
            );
            let pso = match made {
                Ok(pso) => pso,
                // Uncached compute pipeline skipped by `super::blobs::only_if_on_disk`.
                Err(_) if super::blobs::passed_over() => return None,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host pipeline: refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::trace!(?shaders, "host pipeline: made");
            crate::host::name(&pso, || format!("{shaders:?}"));
            let (reuse_bind, partial_bind) = Self::compute_bind_flags(true, &bound);
            let dispatch = bound.first().map(Dispatch::of);
            return Some(HostPipeline {
                compute: true,
                mesh: false,
                mesh_state: None,
                mesh_clock: None,
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                slots: 0,
                inputs: Vec::new(),
                rects: false,
                state: String::new(),
                samples: 1,
                sample_mask: u32::MAX,
                quad_stage: false,
                reuse_bind,
                partial_bind,
                dispatch,
                card_name: std::sync::OnceLock::new(),
            });
        }
        let Some(g) = g else {
            return refuse("graphics state not kept (plain description)", shaders);
        };
        let depth_bounds = if g.depth_bounds {
            if host.depth_bounds() {
                true
            } else {
                static SEEN: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
                if SEEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed) < 4 {
                    tracing::warn!(
                        "depth bounds test: a pipeline enables it and the host GPU does not support it, its draws pass \
                         at every depth"
                    );
                }
                false
            }
        } else {
            false
        };
        // The variant's sample mask: all enabled, the quad mask in its place.
        let sample_mask = if quad { u32::MAX } else { g.sample_mask };
        let state = if quad { format!("{} quad mask", g.describe()) } else { g.describe() };
        if mesh.is_some() {
            // "triangles": the stream names its topology (`mesh_pipeline`).
            let name = super::blobs::name(
                "mesh triangles",
                &root_blob,
                &[dxil(0), dxil(1)],
                &state,
            );
            // Before the host compiles it: a crash in the driver's compiler
            // leaves this line without the "made" line after it.
            tracing::trace!(?shaders, "host pipeline: creating");
            let pso = match mesh_pipeline(&host.device, &root, code(0), code(1), g, sample_mask, depth_bounds, &name) {
                Ok(pso) => pso,
                // Its blob is on disk: not made now (`super::blobs::unless_on_disk`).
                Err(_) if super::blobs::passed_over() => return None,
                Err(e) => {
                    tracing::warn!(error = %e, ?shaders, "host mesh pipeline: refused");
                    host.log_messages();
                    return None;
                }
            };
            tracing::trace!(?shaders, "host mesh pipeline: made");
            crate::host::name(&pso, || format!("{shaders:?}"));
            Self::plan_shared_reads(&mut bound);
            let (reuse_bind, partial_bind) = Self::compute_bind_flags(false, &bound);
            return Some(HostPipeline {
                compute: false,
                mesh: true,
                mesh_state: mesh_state_bundle(&host.device, &pso, &bound, quad),
                mesh_clock: MeshBindClock::selected(&bound, quad),
                pso,
                root,
                stages: bound,
                name: format!("{shaders:?}"),
                slots: 0,
                inputs: Vec::new(),
                rects: false,
                state: String::new(),
                samples: g.samples.Count.max(1),
                sample_mask: g.sample_mask,
                quad_stage: quad_stage.is_some(),
                reuse_bind,
                partial_bind,
                dispatch: None,
                card_name: std::sync::OnceLock::new(),
            });
        }

        // A pipeline the title makes for rectangles gets a geometry stage
        // that completes each one from the three vertices the vertex
        // shader made. Without it (refused here or by the host) the draws
        // fall back on what `draw` does for rectangles.
        let mut rect_gs = None;
        if g.topology.0 == RECTANGLES {
            let ps = stages.get(1).and_then(|&(s, _, quad)| translation(s, quad));
            let vs = &stages[0].0.translated()?.host.dxil;
            match larp_shader::emit::rect_list_gs(vs, ps.map(|t| &t.host.dxil[..])) {
                Ok(gs) => rect_gs = Some(gs),
                Err(e) => tracing::warn!(error = %e, ?shaders, "rectangle geometry stage: not made, the draws fall back"),
            }
        }
        let mut desc = D3D12_GRAPHICS_PIPELINE_STATE_DESC {
            // SAFETY: a borrowed pointer the description never releases.
            pRootSignature: unsafe { std::mem::transmute_copy(&root) },
            VS: code(0),
            PS: code(1),
            GS: rect_gs.as_ref().map_or(D3D12_SHADER_BYTECODE::default(), |gs| {
                D3D12_SHADER_BYTECODE {
                    pShaderBytecode: gs.as_ptr().cast(),
                    BytecodeLength: gs.len(),
                }
            }),
            BlendState: host_blend(&g.blend, &g.targets),
            SampleMask: sample_mask,
            RasterizerState: g.rasterizer,
            DepthStencilState: g.depth,
            InputLayout: D3D12_INPUT_LAYOUT_DESC {
                pInputElementDescs: g.inputs.as_ptr(),
                NumElements: g.inputs.len() as u32,
            },
            IBStripCutValue: g.strip_cut,
            // The console's rectangle and quad types draw as triangles on
            // the host (see `draw`).
            PrimitiveTopologyType: match g.topology.0 {
                RECTANGLES | QUADS => D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
                _ => g.topology,
            },
            NumRenderTargets: g.targets.NumRenderTargets,
            RTVFormats: g.targets.RTFormats,
            DSVFormat: g.depth_format,
            SampleDesc: g.samples,
            ..Default::default()
        };
        // A pipeline with the geometry stage has a name of its own on
        // disk; the others keep theirs.
        let name = |gs: Option<&Vec<u8>>| match gs {
            Some(gs) => super::blobs::name(
                "graphics rectangles",
                &root_blob,
                &[dxil(0), dxil(1), &gs[..]],
                &state,
            ),
            None => super::blobs::name(
                "graphics",
                &root_blob,
                &[dxil(0), dxil(1)],
                &state,
            ),
        };
        let make = |desc: &D3D12_GRAPHICS_PIPELINE_STATE_DESC, name: &str| {
            if depth_bounds {
                return graphics_depth_bounds_pipeline(&host.device, &root, desc, g.depth1(), name);
            }
            super::blobs::pipeline(
                name,
                "graphics",
                // SAFETY: the description points at live data; the cached
                // blob outlives the call.
                |cached| unsafe {
                    host.device.CreateGraphicsPipelineState(&*with_cached(desc, cached, |d, c| d.CachedPSO = c))
                },
            )
        };
        // Before the host compiles it: a crash in the driver's compiler
        // leaves this line without the "made" line after it.
        tracing::trace!(?shaders, "host pipeline: creating");
        let mut made = make(&desc, &name(rect_gs.as_ref()));
        if made.is_err() && super::blobs::passed_over() {
            // Its blob is on disk: not made now (`super::blobs::unless_on_disk`).
            return None;
        }
        if made.is_err() && rect_gs.is_some() {
            // The host refused the geometry stage: once more without it.
            tracing::warn!(?shaders, "host pipeline: refused with the rectangle geometry stage, made again without it");
            host.log_messages();
            desc.GS = D3D12_SHADER_BYTECODE::default();
            rect_gs = None;
            made = make(&desc, &name(None));
        }
        let pso = match made {
            Ok(pso) => pso,
            Err(e) => {
                tracing::warn!(error = %e, ?shaders, "host pipeline: refused");
                host.log_messages();
                return None;
            }
        };
        tracing::trace!(?shaders, "host pipeline: made");
        crate::host::name(&pso, || format!("{shaders:?}"));
        tracing::trace!(
            ?shaders,
            depth = ?g.depth,
            depth_bounds,
            dsv = g.depth_format.0,
            targets = ?&g.targets.RTFormats[..g.targets.NumRenderTargets.min(8) as usize],
            blend = ?g.blend.RenderTarget[0],
            cull = g.rasterizer.CullMode.0,
            "host pipeline: graphics state"
        );
        Self::plan_shared_reads(&mut bound);
        let (reuse_bind, partial_bind) = Self::compute_bind_flags(false, &bound);
        Some(HostPipeline {
            compute: false,
            mesh: false,
            mesh_state: None,
            mesh_clock: None,
            pso,
            root,
            stages: bound,
            name: format!("{shaders:?}"),
            slots: g.slots(),
            inputs: g.elements(),
            rects: rect_gs.is_some(),
            samples: g.samples.Count.max(1),
            sample_mask: g.sample_mask,
            quad_stage: quad_stage.is_some(),
            reuse_bind,
            partial_bind,
            dispatch: None,
            card_name: std::sync::OnceLock::new(),
            state: {
                let (d, r, b) = (&g.depth, &g.rasterizer, &g.blend.RenderTarget[0]);
                let face = |f: &D3D12_DEPTH_STENCILOP_DESC| {
                    format!(
                        "fail {} depth-fail {} pass {} func {}",
                        f.StencilFailOp.0, f.StencilDepthFailOp.0, f.StencilPassOp.0, f.StencilFunc.0
                    )
                };
                let bounds = if depth_bounds { " bounds true" } else { "" };
                format!(
                    "depth {} write {} func {}{bounds}; stencil {} read {:#x} write {:#x} front [{}] back [{}]; cull {} front-ccw {}; blend {} src {} dst {} op {} mask {:#x}",
                    d.DepthEnable.as_bool(),
                    d.DepthWriteMask.0,
                    d.DepthFunc.0,
                    d.StencilEnable.as_bool(),
                    d.StencilReadMask,
                    d.StencilWriteMask,
                    face(&d.FrontFace),
                    face(&d.BackFace),
                    r.CullMode.0,
                    r.FrontCounterClockwise.as_bool(),
                    b.BlendEnable.as_bool(),
                    b.SrcBlend.0,
                    b.DestBlend.0,
                    b.BlendOp.0,
                    b.RenderTargetWriteMask
                )
            },
        })
    }
}

/// The host's cached pipeline in `cached` (none: an empty one), as a
/// description or a stream gives it at creation (`pipeline::blobs`).
fn cached_pso(cached: Option<&[u8]>) -> D3D12_CACHED_PIPELINE_STATE {
    cached.map_or(D3D12_CACHED_PIPELINE_STATE::default(), |bytes| D3D12_CACHED_PIPELINE_STATE {
        pCachedBlob: bytes.as_ptr().cast(),
        CachedBlobSizeInBytes: bytes.len(),
    })
}

/// A copy of `desc` with `cached` set in it by `set` (`pipeline::blobs`).
/// Bit for bit, and never dropped: the description's root signature is a
/// borrowed pointer that neither copy releases.
fn with_cached<D>(
    desc: &D,
    cached: Option<&[u8]>,
    set: impl FnOnce(&mut D, D3D12_CACHED_PIPELINE_STATE),
) -> std::mem::ManuallyDrop<D> {
    // SAFETY: a plain description; the copy is never dropped (above).
    let mut copy = std::mem::ManuallyDrop::new(unsafe { std::ptr::read(desc) });
    set(&mut copy, cached_pso(cached));
    copy
}

/// A stream subobject: its type, then its description, pointer-aligned.
#[repr(C, align(8))]
struct Sub<T>(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE, T);

fn stream_pipeline<S>(
    device: &ID3D12Device,
    stream: &mut S,
    name: &str,
    kind: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    /// The stream with a cached pipeline after its subobjects
    /// (`pipeline::blobs`).
    #[repr(C)]
    struct Cached<S> {
        stream: std::mem::ManuallyDrop<S>,
        cached: Sub<D3D12_CACHED_PIPELINE_STATE>,
    }
    let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
        SizeInBytes: size_of::<S>(),
        pPipelineStateSubobjectStream: std::ptr::from_mut(stream).cast(),
    };
    let device = device.cast::<ID3D12Device2>()?;
    super::blobs::pipeline(
        name,
        kind,
        |cached| match cached {
            // SAFETY: the stream holds whole subobjects pointing at live data.
            None => unsafe { device.CreatePipelineState(&desc) },
            Some(_) => {
                let mut with = Cached {
                    // SAFETY: subobjects of plain data and borrowed
                    // pointers, copied bit for bit and never dropped.
                    stream: std::mem::ManuallyDrop::new(unsafe { std::ptr::read(&*stream) }),
                    cached: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_CACHED_PSO, cached_pso(cached)),
                };
                let desc = D3D12_PIPELINE_STATE_STREAM_DESC {
                    SizeInBytes: size_of::<Cached<S>>(),
                    pPipelineStateSubobjectStream: std::ptr::from_mut(&mut with).cast(),
                };
                // SAFETY: as above; the cached blob outlives the call.
                unsafe { device.CreatePipelineState(&desc) }
            }
        },
    )
}

/// A graphics pipeline enabling the depth bounds test: `D3D12_GRAPHICS_PIPELINE_STATE_DESC`
/// has no field for `DepthBoundsTestEnable`, so it is created and loaded as a
/// pipeline-state stream with `DEPTH_STENCIL1`.
fn graphics_depth_bounds_pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    d: &D3D12_GRAPHICS_PIPELINE_STATE_DESC,
    depth: D3D12_DEPTH_STENCIL_DESC1,
    name: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    #[repr(C)]
    struct Stream {
        root: Sub<*mut std::ffi::c_void>,
        vs: Sub<D3D12_SHADER_BYTECODE>,
        ps: Sub<D3D12_SHADER_BYTECODE>,
        blend: Sub<D3D12_BLEND_DESC>,
        mask: Sub<u32>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D3D12_DEPTH_STENCIL_DESC1>,
        input: Sub<D3D12_INPUT_LAYOUT_DESC>,
        strip_cut: Sub<D3D12_INDEX_BUFFER_STRIP_CUT_VALUE>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
        targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        dsv: Sub<DXGI_FORMAT>,
        samples: Sub<DXGI_SAMPLE_DESC>,
    }
    #[repr(C)]
    struct StreamGs {
        base: Stream,
        gs: Sub<D3D12_SHADER_BYTECODE>,
    }
    let targets = D3D12_RT_FORMAT_ARRAY {
        RTFormats: d.RTVFormats,
        NumRenderTargets: d.NumRenderTargets,
    };
    let base = Stream {
        root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
        vs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_VS, d.VS),
        ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, d.PS),
        blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, d.BlendState),
        mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, d.SampleMask),
        raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, d.RasterizerState),
        depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, depth),
        input: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_INPUT_LAYOUT, d.InputLayout),
        strip_cut: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_IB_STRIP_CUT_VALUE, d.IBStripCutValue),
        topology: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY, d.PrimitiveTopologyType),
        targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, targets),
        dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, d.DSVFormat),
        samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, d.SampleDesc),
    };
    if d.GS.pShaderBytecode.is_null() {
        let mut stream = base;
        stream_pipeline(device, &mut stream, name, "graphics")
    } else {
        let mut stream = StreamGs {
            base,
            gs: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_GS, d.GS),
        };
        stream_pipeline(device, &mut stream, name, "graphics")
    }
}

/// A mesh pipeline from the title's graphics state: the pipeline-state
/// stream form (no input layout).
///
/// The stream names a triangle topology, which D3D12 does not need for a
/// mesh shader but the debug layer wants to agree with the shader (1323).
/// The translation makes triangle mesh shaders only (`mesh_prologue`
/// refuses others).
fn mesh_pipeline(
    device: &ID3D12Device,
    root: &ID3D12RootSignature,
    ms: D3D12_SHADER_BYTECODE,
    ps: D3D12_SHADER_BYTECODE,
    g: &GraphicsState,
    sample_mask: u32,
    depth_bounds: bool,
    name: &str,
) -> windows::core::Result<ID3D12PipelineState> {
    use windows::core::Interface;
    #[repr(C)]
    struct Stream<D> {
        root: Sub<*mut std::ffi::c_void>,
        ms: Sub<D3D12_SHADER_BYTECODE>,
        ps: Sub<D3D12_SHADER_BYTECODE>,
        blend: Sub<D3D12_BLEND_DESC>,
        mask: Sub<u32>,
        raster: Sub<D3D12_RASTERIZER_DESC>,
        depth: Sub<D>,
        targets: Sub<D3D12_RT_FORMAT_ARRAY>,
        dsv: Sub<DXGI_FORMAT>,
        samples: Sub<DXGI_SAMPLE_DESC>,
        topology: Sub<D3D12_PRIMITIVE_TOPOLOGY_TYPE>,
    }
    let build = |depth: Sub<_>| {
        let mut stream = Stream {
            root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
            ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, ms),
            ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, ps),
            blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, host_blend(&g.blend, &g.targets)),
            mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, sample_mask),
            raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer),
            depth,
            targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets),
            dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format),
            samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples),
            topology: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY,
                D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            ),
        };
        stream_pipeline(device, &mut stream, name, "mesh")
    };
    if depth_bounds {
        let mut stream = Stream {
            root: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_ROOT_SIGNATURE, root.as_raw()),
            ms: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_MS, ms),
            ps: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PS, ps),
            blend: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_BLEND, host_blend(&g.blend, &g.targets)),
            mask: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_MASK, sample_mask),
            raster: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RASTERIZER, g.rasterizer),
            depth: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL1, g.depth1()),
            targets: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_RENDER_TARGET_FORMATS, g.targets),
            dsv: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL_FORMAT, g.depth_format),
            samples: Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_SAMPLE_DESC, g.samples),
            topology: Sub(
                D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_PRIMITIVE_TOPOLOGY,
                D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,
            ),
        };
        stream_pipeline(device, &mut stream, name, "mesh")
    } else {
        build(Sub(D3D12_PIPELINE_STATE_SUBOBJECT_TYPE_DEPTH_STENCIL, g.depth))
    }
}

fn root_signature(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> windows::core::Result<(ID3D12RootSignature, Vec<u8>)> {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("LARP_CACHE_ROOT_LAYOUTS").is_some_and(|value| value == "1")) {
        return serialize_root_signature(device, params, samplers, compute);
    }
    use std::sync::{LazyLock, RwLock};
    use windows::core::Interface;
    type CachedLayout = (ID3D12RootSignature, Vec<u8>);
    type Layouts = std::collections::HashMap<Vec<u32>, CachedLayout>;
    static CACHE: LazyLock<RwLock<Layouts>> = LazyLock::new(Default::default);
    let Some(key) = root_layout_key(device.as_raw() as usize, params, samplers, compute) else {
        return serialize_root_signature(device, params, samplers, compute);
    };
    if let Some(cached) = CACHE.read().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return Ok(cached.clone());
    }
    let made = serialize_root_signature(device, params, samplers, compute)?;
    let mut cache = CACHE.write().unwrap_or_else(|e| e.into_inner());
    if let Some(cached) = cache.get(&key) {
        return Ok(cached.clone());
    }
    // The root retains its device, so the pointer in the key remains unique.
    if cache.len() < 4096 {
        cache.insert(key, made.clone());
    }
    Ok(made)
}

fn root_layout_key(
    device: usize,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> Option<Vec<u32>> {
    let mut key = Vec::with_capacity(5 + params.len() * 5 + samplers.len() * 13);
    key.extend([device as u32, (device as u64 >> 32) as u32, u32::from(compute), params.len() as u32, samplers.len() as u32]);
    for p in params {
        key.extend([p.ParameterType.0 as u32, p.ShaderVisibility.0 as u32]);
        // SAFETY: run builds these parameters and keeps the boxed ranges live.
        unsafe {
            match p.ParameterType {
                D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS => {
                    let c = p.Anonymous.Constants;
                    key.extend([c.ShaderRegister, c.RegisterSpace, c.Num32BitValues]);
                }
                D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE => {
                    let t = p.Anonymous.DescriptorTable;
                    if t.NumDescriptorRanges != 1 || t.pDescriptorRanges.is_null() {
                        return None;
                    }
                    let r = &*t.pDescriptorRanges;
                    key.extend([r.RangeType.0 as u32, r.NumDescriptors, r.BaseShaderRegister, r.RegisterSpace,
                        r.Flags.0 as u32, r.OffsetInDescriptorsFromTableStart]);
                }
                D3D12_ROOT_PARAMETER_TYPE_CBV | D3D12_ROOT_PARAMETER_TYPE_SRV | D3D12_ROOT_PARAMETER_TYPE_UAV => {
                    let d = p.Anonymous.Descriptor;
                    key.extend([d.ShaderRegister, d.RegisterSpace, d.Flags.0 as u32]);
                }
                _ => return None,
            }
        }
    }
    for s in samplers {
        key.extend([
            s.Filter.0 as u32, s.AddressU.0 as u32, s.AddressV.0 as u32, s.AddressW.0 as u32,
            s.MipLODBias.to_bits(), s.MaxAnisotropy, s.ComparisonFunc.0 as u32, s.BorderColor.0 as u32,
            s.MinLOD.to_bits(), s.MaxLOD.to_bits(), s.ShaderRegister, s.RegisterSpace, s.ShaderVisibility.0 as u32,
        ]);
    }
    Some(key)
}

fn serialize_root_signature(
    device: &ID3D12Device,
    params: &[D3D12_ROOT_PARAMETER1],
    samplers: &[D3D12_STATIC_SAMPLER_DESC],
    compute: bool,
) -> windows::core::Result<(ID3D12RootSignature, Vec<u8>)> {
    let input = if compute {
        D3D12_ROOT_SIGNATURE_FLAG_NONE
    } else {
        D3D12_ROOT_SIGNATURE_FLAG_ALLOW_INPUT_ASSEMBLER_INPUT_LAYOUT
    };
    let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
        Version: windows::Win32::Graphics::Direct3D12::D3D_ROOT_SIGNATURE_VERSION_1_1,
        Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 {
            Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 {
                NumParameters: params.len() as u32,
                pParameters: params.as_ptr(),
                NumStaticSamplers: samplers.len() as u32,
                pStaticSamplers: samplers.as_ptr(),
                Flags: input
                    | D3D12_ROOT_SIGNATURE_FLAG_CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED
                    | D3D12_ROOT_SIGNATURE_FLAG_SAMPLER_HEAP_DIRECTLY_INDEXED,
            },
        },
    };
    // SAFETY: the description points at live arrays; the blob is read in
    // full before it is released.
    unsafe {
        let mut blob: Option<ID3DBlob> = None;
        let mut error: Option<ID3DBlob> = None;
        if let Err(e) = D3D12SerializeVersionedRootSignature(&desc, &mut blob, Some(&mut error)) {
            if let Some(error) = error {
                let text = std::slice::from_raw_parts(
                    error.GetBufferPointer().cast::<u8>(),
                    error.GetBufferSize(),
                );
                tracing::warn!("host root signature: not serialized: {}", String::from_utf8_lossy(text));
            }
            return Err(e);
        }
        let blob = blob.ok_or_else(windows::core::Error::empty)?;
        let bytes =
            std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        Ok((cached_root(device, bytes)?, bytes.to_vec()))
    }
}

/// Retain an identical serialized root signature for PSOs on the same device.
fn cached_root(device: &ID3D12Device, bytes: &[u8]) -> windows::core::Result<ID3D12RootSignature> {
    use std::collections::HashMap;
    use std::sync::{LazyLock, OnceLock, RwLock};
    use windows::core::Interface;
    static ON: OnceLock<bool> = OnceLock::new();
    if !*ON.get_or_init(|| std::env::var_os("LARP_CACHE_HOST_ROOT_SIGNATURES").is_some_and(|value| value == "1")) {
        // SAFETY: `bytes` is the serializer's complete output.
        return unsafe { device.CreateRootSignature(0, bytes) };
    }
    type Roots = HashMap<usize, HashMap<Vec<u8>, ID3D12RootSignature>>;
    static ROOTS: LazyLock<RwLock<Roots>> = LazyLock::new(Default::default);
    let key = device.as_raw() as usize;
    if let Some(root) = ROOTS.read().unwrap_or_else(|e| e.into_inner()).get(&key).and_then(|roots| roots.get(bytes)) {
        return Ok(root.clone());
    }
    // SAFETY: same serialized bytes. The device call holds no cache lock.
    let made: ID3D12RootSignature = unsafe { device.CreateRootSignature(0, bytes)? };
    let mut roots = ROOTS.write().unwrap_or_else(|e| e.into_inner());
    let roots = roots.entry(key).or_default();
    if let Some(root) = roots.get(bytes) {
        return Ok(root.clone());
    }
    // A live root signature retains its device. The bounded cache keeps
    // that reference, so its address cannot be reused by another device.
    if roots.len() < 4096 {
        roots.insert(bytes.to_vec(), made.clone());
    }
    Ok(made)
}
