import 'package:flutter/material.dart';
import 'rust_ffi.dart';

class MeshNodesScreen extends StatefulWidget {
  const MeshNodesScreen({super.key});

  @override
  State<MeshNodesScreen> createState() => _MeshNodesScreenState();
}

class _MeshNodesScreenState extends State<MeshNodesScreen> {
  List<dynamic> _nodes = [];
  bool _isLoading = true;

  @override
  void initState() {
    super.initState();
    _refreshNodes();
  }

  void _refreshNodes() {
    setState(() {
      _isLoading = true;
    });
    try {
      final nodesList = RustFfi.getMeshNodes();
      setState(() {
        _nodes = nodesList;
        _isLoading = false;
      });
    } catch (e) {
      debugPrint('[Mesh Screen] Refresh failed: $e');
      setState(() {
        _isLoading = false;
      });
    }
  }

  @override
  Widget build(BuildContext context) {
    return Scaffold(
      backgroundColor: const Color(0xFF0B0C10),
      appBar: AppBar(
        backgroundColor: const Color(0xFF191C24),
        title: const Text(
          'Paired Mesh Devices',
          style: TextStyle(fontWeight: FontWeight.w800, letterSpacing: -0.5, color: Colors.white),
        ),
        actions: [
          IconButton(
            icon: const Icon(Icons.refresh, color: Colors.white),
            onPressed: _refreshNodes,
          ),
        ],
        elevation: 0,
      ),
      body: _isLoading
          ? const Center(
              child: CircularProgressIndicator(
                color: Color(0xFF8A2BE2),
              ),
            )
          : _nodes.isEmpty
              ? _buildEmptyState()
              : _buildNodesList(),
    );
  }

  Widget _buildEmptyState() {
    return Center(
      child: Padding(
        padding: const EdgeInsets.all(24.0),
        child: Column(
          mainAxisAlignment: MainAxisAlignment.center,
          children: [
            const Text(
              '📡',
              style: TextStyle(fontSize: 60),
            ),
            const SizedBox(height: 16),
            const Text(
              'No Mesh Nodes Found',
              style: TextStyle(color: Colors.white, fontSize: 18, fontWeight: FontWeight.bold),
            ),
            const SizedBox(height: 8),
            Text(
              'Pair your phone to a PC to register it in the local workspace registry.',
              textAlign: TextAlign.center,
              style: TextStyle(color: Colors.grey[400], fontSize: 13),
            ),
          ],
        ),
      ),
    );
  }

  Widget _buildNodesList() {
    return ListView.builder(
      padding: const EdgeInsets.all(16),
      itemCount: _nodes.length,
      itemBuilder: (context, index) {
        final node = _nodes[index] as Map<String, dynamic>;
        final deviceId = node['device_id'] ?? 'Unknown ID';
        final nodeType = node['node_type'] ?? 'Node';
        final trustLevel = node['trust_level'] ?? 'Pending';
        final lastSeenStr = node['last_seen_str'] ?? '🔴 Offline';
        final List<dynamic> permissions = node['permissions'] ?? [];

        final bool isOnline = lastSeenStr.contains('🟢') || lastSeenStr.toLowerCase().contains('online');

        IconData deviceIcon = Icons.computer;
        if (nodeType.toLowerCase().contains('phone') || nodeType.toLowerCase().contains('mobile')) {
          deviceIcon = Icons.phone_android;
        } else if (nodeType.toLowerCase().contains('server')) {
          deviceIcon = Icons.dns;
        } else if (nodeType.toLowerCase().contains('browser')) {
          deviceIcon = Icons.language;
        }

        return Container(
          margin: const EdgeInsets.only(bottom: 12),
          padding: const EdgeInsets.all(16),
          decoration: BoxDecoration(
            color: const Color(0xFF191C24),
            borderRadius: BorderRadius.circular(16),
            border: Border.all(color: Colors.white.withValues(alpha: 0.06)),
          ),
          child: Column(
            crossAxisAlignment: CrossAxisAlignment.start,
            children: [
              Row(
                children: [
                  CircleAvatar(
                    backgroundColor: const Color(0xFF8A2BE2).withValues(alpha: 0.15),
                    child: Icon(deviceIcon, color: const Color(0xFF8A2BE2)),
                  ),
                  const SizedBox(width: 12),
                  Expanded(
                    child: Column(
                      crossAxisAlignment: CrossAxisAlignment.start,
                      children: [
                        Text(
                          '$nodeType Node',
                          style: const TextStyle(
                            color: Colors.white,
                            fontWeight: FontWeight.bold,
                            fontSize: 15,
                          ),
                        ),
                        const SizedBox(height: 2),
                        Text(
                          'ID: ${deviceId.length > 20 ? "${deviceId.substring(0, 16)}..." : deviceId}',
                          style: TextStyle(
                            color: Colors.grey[500],
                            fontFamily: 'monospace',
                            fontSize: 11,
                          ),
                        ),
                      ],
                    ),
                  ),
                  Container(
                    padding: const EdgeInsets.symmetric(horizontal: 10, vertical: 4),
                    decoration: BoxDecoration(
                      color: isOnline ? Colors.green.withValues(alpha: 0.12) : Colors.red.withValues(alpha: 0.12),
                      borderRadius: BorderRadius.circular(100),
                    ),
                    child: Text(
                      lastSeenStr,
                      style: TextStyle(
                        color: isOnline ? Colors.greenAccent : Colors.redAccent,
                        fontWeight: FontWeight.bold,
                        fontSize: 11,
                      ),
                    ),
                  ),
                ],
              ),
              const SizedBox(height: 16),
              const Divider(color: Colors.white12, height: 1),
              const SizedBox(height: 12),
              Row(
                mainAxisAlignment: MainAxisAlignment.spaceBetween,
                children: [
                  Text(
                    'Trust Status: $trustLevel',
                    style: TextStyle(color: Colors.grey[400], fontSize: 12),
                  ),
                  Text(
                    'Version: 1.0',
                    style: TextStyle(color: Colors.grey[600], fontSize: 11),
                  ),
                ],
              ),
              if (permissions.isNotEmpty) ...[
                const SizedBox(height: 12),
                Text(
                  'Allowed Capabilities:',
                  style: TextStyle(color: Colors.grey[500], fontSize: 11, fontWeight: FontWeight.bold),
                ),
                const SizedBox(height: 6),
                Wrap(
                  spacing: 6,
                  runSpacing: 6,
                  children: permissions.map((p) {
                    return Container(
                      padding: const EdgeInsets.symmetric(horizontal: 8, vertical: 3),
                      decoration: BoxDecoration(
                        color: Colors.white.withValues(alpha: 0.04),
                        borderRadius: BorderRadius.circular(4),
                        border: Border.all(color: Colors.white.withValues(alpha: 0.06)),
                      ),
                      child: Text(
                        p.toString().replaceAll('_', ' '),
                        style: const TextStyle(color: Colors.white70, fontSize: 10),
                      ),
                    );
                  }).toList(),
                ),
              ],
            ],
          ),
        );
      },
    );
  }
}
