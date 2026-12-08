/** What a disconnect says about the vendor: removing Macro's connection never revokes access by itself. */
export default {
  revoked: 'Access revoked at {{name}}.',
  notRevocable:
    'Macro removed the connection, but {{name}} may still list access: revoke it in {{name}}’s settings.',
  failed:
    'Macro removed the connection, but {{name}} didn’t confirm revoking access: revoke it in {{name}}’s settings, or reconnect and disconnect again later.',
};
