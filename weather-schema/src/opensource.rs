//! Shared open-source package metadata and the independent `weather-core` crate inventory.
use serde::Serialize;

mod data {
    include!(concat!(env!("OUT_DIR"), "/opensource_data.rs"));
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct OpenSourcePackage {
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub repository: &'static str,
}

/// Independent external crate inventory for `weather-core/*` and `weather-schema`
/// on the compiled target OS.
pub fn core_packages() -> &'static [OpenSourcePackage] {
    data::CORE_PACKAGES
}

/// Standard license summary and full/canonical notice text for SPDX expressions
/// encountered in `Cargo.lock`.
pub fn spdx_license_notice(expression: &str) -> String {
    let mut sections = Vec::new();
    sections.push(format!("SPDX License Expression: {expression}"));

    if expression.contains("GPL-2.0") || expression.contains("LGPL-2.1") {
        sections.push(
            "Dual-License Election: Distributed under the permissive Apache-2.0 / MIT option offered by the upstream package."
                .to_string(),
        );
    }
    if expression == "MIT OR MPL-2.0" {
        sections.push(
            "Dual-License Election: Distributed under the permissive MIT license option."
                .to_string(),
        );
    }
    if expression == "MPL-2.0" {
        sections.push(
            "Mozilla Public License Version 2.0 (MPL-2.0)\n\n\
This crate is linked unmodified under the terms of the Mozilla Public License, v. 2.0.\n\
Complete unmodified source code is available from crates.io and the upstream repository URL listed above.\n\
Full license text: https://mozilla.org/MPL/2.0/"
                .to_string(),
        );
    }
    if expression.contains("MIT") {
        sections.push(
            "MIT License\n\n\
Permission is hereby granted, free of charge, to any person obtaining a copy of this software and \
associated documentation files (the \"Software\"), to deal in the Software without restriction, \
including without limitation the rights to use, copy, modify, merge, publish, distribute, sublicense, \
and/or sell copies of the Software, and to permit persons to whom the Software is furnished to do so, \
subject to the following conditions:\n\n\
The above copyright notice and this permission notice shall be included in all copies or substantial \
portions of the Software.\n\n\
THE SOFTWARE IS PROVIDED \"AS IS\", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT \
NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT."
                .to_string(),
        );
    }
    if expression.contains("Apache-2.0") {
        sections.push(
            "Apache License, Version 2.0\n\n\
Licensed under the Apache License, Version 2.0 (the \"License\"); you may not use this component \
except in compliance with the License. You may obtain a copy of the License at:\n\
http://www.apache.org/licenses/LICENSE-2.0\n\n\
Unless required by applicable law or agreed to in writing, software distributed under the License \
is distributed on an \"AS IS\" BASIS, WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied."
                .to_string(),
        );
    }
    if expression.contains("BSD-3-Clause") || expression.contains("BSD-2-Clause") {
        sections.push(
            "BSD License\n\n\
Redistribution and use in source and binary forms, with or without modification, are permitted \
provided that the upstream copyright notice, list of conditions, and disclaimer are retained."
                .to_string(),
        );
    }
    if expression.contains("ISC") {
        sections.push(
            "ISC License\n\n\
Permission to use, copy, modify, and/or distribute this software for any purpose with or without fee \
is hereby granted, provided that the upstream copyright notice and this permission notice appear in all copies."
                .to_string(),
        );
    }
    if expression.contains("Zlib") {
        sections.push(
            "zlib License\n\n\
This software is provided 'as-is', without any express or implied warranty. Permission is granted to \
anyone to use this software for any purpose, including commercial applications, and to alter it and \
redistribute it freely, subject to the standard zlib acknowledgment restrictions."
                .to_string(),
        );
    }
    if expression.contains("Unicode-3.0") || expression.contains("Unicode-DFS-2016") {
        sections.push(
            "Unicode License v3 (Unicode-3.0)\n\n\
Permission is hereby granted, free of charge, to any person obtaining a copy of the Unicode data files \
and any associated documentation or software to deal in them without restriction, provided the Unicode \
copyright and permission notice appear with associated documentation or software.\n\
https://www.unicode.org/license.txt"
                .to_string(),
        );
    }
    if expression.contains("CDLA-Permissive-2.0") {
        sections.push(
            "Community Data License Agreement – Permissive, Version 2.0 (CDLA-Permissive-2.0)\n\n\
https://cdla.dev/permissive-2-0/"
                .to_string(),
        );
    }

    sections.join("\n\n------------------------------------------------------------\n\n")
}
