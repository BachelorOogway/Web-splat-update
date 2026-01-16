#!/usr/bin/env python3
import re

# Read the file
with open(r'd:\iw\DigitalTwins\web-splat\src\bin\camera_trajectory.rs', 'r', encoding='utf-8') as f:
    content = f.read()

# Fix the import line with escaped newline
content = content.replace(r'use std::sync::Arc;\nuse std::collections::HashMap;', 
                         'use std::sync::Arc;\nuse std::collections::HashMap;')

# Write back
with open(r'd:\iw\DigitalTwins\web-splat\src\bin\camera_trajectory.rs', 'w', encoding='utf-8') as f:
    f.write(content)

print("Fixed import statements")