//! Node and pod use read from the context's Prometheus when the cluster serves no metrics API
//! (owner decision 2026-12-17, `design/mock/NOTES.md` "Overview capacity without
//! metrics-server"). metrics-server, when served, is used and these are not asked: the two
//! sources are never merged or averaged (owner decision 2026-12-01).
//!
//! The figures come from named instant queries ([`UsageQuery`], closed, rule A3); the `PromQL` for
//! each lives in `kubecortex-api`. A node or pod with no series is named as not measured, never 0
//! (rule A1). Values are exact integers (rule A8).

use crate::{Exporter, MetricUnit};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::SystemTime;

/// A named instant query for the fallback figures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum UsageQuery {
    /// Cores per node-exporter target (node-exporter), millicores.
    NodeCpuCores,
    /// CPU in use per target: cores minus the idle rate (node-exporter), millicores.
    NodeCpuUsed,
    /// `MemTotal` per target (node-exporter), bytes.
    NodeMemoryTotal,
    /// `MemTotal - MemAvailable` per target (node-exporter), bytes.
    NodeMemoryUsed,
    /// CPU in use per pod, summed over its containers (cAdvisor), millicores.
    PodCpu,
    /// Memory working set per pod, summed over its containers (cAdvisor), bytes.
    PodMemory,
}

impl UsageQuery {
    /// The node queries, in the order they are asked.
    pub const NODE: [Self; 4] = [
        Self::NodeCpuCores,
        Self::NodeCpuUsed,
        Self::NodeMemoryTotal,
        Self::NodeMemoryUsed,
    ];
    /// The pod queries, in the order they are asked.
    pub const POD: [Self; 2] = [Self::PodCpu, Self::PodMemory];

    /// The unit of its values.
    #[must_use]
    pub fn unit(self) -> MetricUnit {
        match self {
            Self::NodeCpuCores | Self::NodeCpuUsed | Self::PodCpu => MetricUnit::Millicores,
            Self::NodeMemoryTotal | Self::NodeMemoryUsed | Self::PodMemory => MetricUnit::Bytes,
        }
    }

    /// Who exports the series it reads.
    #[must_use]
    pub fn exporter(self) -> Exporter {
        match self {
            Self::NodeCpuCores
            | Self::NodeCpuUsed
            | Self::NodeMemoryTotal
            | Self::NodeMemoryUsed => Exporter::NodeExporter,
            Self::PodCpu | Self::PodMemory => Exporter::Cadvisor,
        }
    }
}

/// One series of an instant answer, in the query's unit, rounded up from the decimal text.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageSample {
    /// The series' labels, without `__name__`.
    pub labels: BTreeMap<String, String>,
    /// The value. Never negative: a negative sample is left out and named by the read.
    pub value: u64,
}

/// One node-exporter target's four figures, joined on its labels. A figure the target has no
/// series for is `None`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeExporterReading {
    /// The target's labels (`instance`, `job`, and `node` where relabelling adds one).
    pub labels: BTreeMap<String, String>,
    /// CPU in use, millicores.
    pub cpu_used_millis: Option<u64>,
    /// Cores, as millicores.
    pub cpu_total_millis: Option<u64>,
    /// `MemTotal - MemAvailable`, bytes.
    pub memory_used_bytes: Option<u64>,
    /// `MemTotal`, bytes.
    pub memory_total_bytes: Option<u64>,
}

/// What the node queries answered, before they are matched to Nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeExporterUsage {
    /// The source, as the UI names it: `namespace/service`, or the URL of an External source.
    pub source: String,
    /// When the queries were asked (their evaluation time).
    pub at: SystemTime,
    /// One reading per target, sorted by labels (rule A7).
    pub readings: Vec<NodeExporterReading>,
}

/// One node's use from node-exporter: whole-node figures, denominators included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostUsage {
    /// CPU in use, millicores.
    pub cpu_used_millis: u64,
    /// Cores, as millicores.
    pub cpu_total_millis: u64,
    /// Memory in use (`MemTotal - MemAvailable`), bytes.
    pub memory_used_bytes: u64,
    /// `MemTotal`, bytes.
    pub memory_total_bytes: u64,
}

/// Why a node has no node-exporter figure. Closed (rule A3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum NotMeasured {
    /// No node-exporter series matches the node.
    NoSeries,
    /// More than one series matches it (scraped by two jobs, say). They are never summed or
    /// averaged.
    SeveralSeries,
    /// A series matches it, but one of the four figures is missing or was not readable.
    Incomplete,
}

impl NotMeasured {
    /// The words for it, after the node's name.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::NoSeries => "no node-exporter series",
            Self::SeveralSeries => "more than one node-exporter series",
            Self::Incomplete => "node-exporter figures incomplete",
        }
    }
}

/// A Ready node left out of figures because node-exporter did not measure it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnmeasuredNode {
    /// The node name.
    pub node: String,
    /// Why.
    pub why: NotMeasured,
}

/// Where usage figures come from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UsageSource {
    /// `metrics.k8s.io` (metrics-server): the pods' working set; totals are the Nodes'
    /// allocatable.
    MetricsServer,
    /// The context's Prometheus, because the cluster serves no metrics API: whole nodes from
    /// node-exporter (totals are its cores and `MemTotal`), pods from cAdvisor.
    Prometheus {
        /// The source, as the UI names it (`namespace/service` or a URL).
        source: String,
    },
}
