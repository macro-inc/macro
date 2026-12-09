                                 AND EXISTS (
                                     SELECT 1 FROM (
                                         SELECT participant.domain AS suffix
                                         UNION ALL
                                         SELECT substr(participant.domain, dot + 1)
                                         FROM generate_series(1, length(participant.domain)) dot
                                         WHERE substr(participant.domain, dot, 1) = '.'
                                     ) suffix
                                     WHERE (suffix.suffix IN (SELECT suffix FROM hidden_veto_domains)) IS TRUE
                                 )
                             )
                      )
                  )
